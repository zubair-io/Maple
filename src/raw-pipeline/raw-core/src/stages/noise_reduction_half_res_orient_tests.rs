//! #6246: a host that orients a developed frame before chroma NR (Windows,
//! Apple), or cuts an unstraightened crop out of it (Apple), reproduces the
//! export, which denoises the sensor-framed frame and orients and crops
//! afterwards, when it anchors the grid at `ExifOrientation::nr_grid_origin`
//! plus the crop's top-left. A crop matches away from its edges only: the
//! export's denoise saw the pixels beyond them.
use super::*;
use crate::image::{apply_orientation, ExifOrientation};

const ALL: [ExifOrientation; 8] = [
    ExifOrientation::Normal,
    ExifOrientation::HorizontalFlip,
    ExifOrientation::Rotate180,
    ExifOrientation::VerticalFlip,
    ExifOrientation::Transpose,
    ExifOrientation::Rotate90,
    ExifOrientation::Transverse,
    ExifOrientation::Rotate270,
];

fn speckled(w: u32, h: u32) -> Image {
    let mut img = Image::new(w, h, ColorSpace::SceneLinearRec2020);
    for (i, p) in img.pixels.iter_mut().enumerate() {
        let v = (i as u32).wrapping_mul(0x9E37_79B9) >> 8;
        let n = |k: u32| ((v.rotate_left(k * 7) & 0xFFFF) as f32 / 65536.0 - 0.5) * 0.06;
        *p = [0.2 + n(1), 0.22 + n(2), 0.25 + n(3)];
    }
    img
}

fn oriented(img: &Image, orient: ExifOrientation) -> Image {
    let flat: Vec<f32> = img.pixels.iter().flatten().copied().collect();
    let (w, h, out) = apply_orientation(&flat, img.width, img.height, orient);
    let mut next = Image::new(w, h, img.space);
    next.pixels = out.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
    next
}

fn denoised(mut img: Image, origin: [i32; 2]) -> Image {
    let origin = (origin[0], origin[1]);
    apply_color_half_res_cancellable(&mut img, 25.0, CancelToken::never(), None, 100, origin);
    img
}

fn max_diff(a: &Image, b: &Image) -> f32 {
    a.pixels
        .iter()
        .flatten()
        .zip(b.pixels.iter().flatten())
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max)
}

#[test]
fn an_oriented_frame_denoised_at_its_grid_origin_matches_the_export() {
    for (w, h) in [(37, 29), (36, 28), (37, 28)] {
        let sensor = speckled(w, h);
        for orient in ALL {
            let export = oriented(&denoised(sensor.clone(), [0, 0]), orient);
            let live = oriented(&sensor, orient);
            let origin = orient.nr_grid_origin(live.width, live.height);
            let error = max_diff(&export, &denoised(live.clone(), origin));
            assert!(error < 1e-5, "{orient:?} {w}x{h}: {error:e} at {origin:?}");
            if origin != [0, 0] {
                let unanchored = max_diff(&export, &denoised(live, [0, 0]));
                assert!(unanchored > 1e-3, "{orient:?} {w}x{h}: {unanchored:e}");
            }
        }
    }
}

fn cut(img: &Image, (x0, y0): (u32, u32), (w, h): (u32, u32)) -> Image {
    let mut out = Image::new(w, h, img.space);
    out.pixels = (y0..y0 + h)
        .flat_map(|y| (x0..x0 + w).map(move |x| (y * img.width + x) as usize))
        .map(|i| img.pixels[i])
        .collect();
    out
}

fn interior_diff(region: &Image, export: &Image, (x0, y0): (u32, u32)) -> f32 {
    let margin = HALF_RES_CHROMA_REACH_PX as u32;
    (margin..region.height - margin)
        .flat_map(|y| (margin..region.width - margin).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let a = region.pixels[(y * region.width + x) as usize];
            let b = export.pixels[((y + y0) * export.width + x + x0) as usize];
            (0..3).map(move |c| (a[c] - b[c]).abs())
        })
        .fold(0.0, f32::max)
}

#[test]
fn an_unstraightened_crop_denoised_at_its_grid_origin_matches_the_export() {
    let sensor = speckled(83, 69);
    for orient in ALL {
        let export = oriented(&denoised(sensor.clone(), [0, 0]), orient);
        let base = orient.nr_grid_origin(export.width, export.height);
        for offset in [(7, 5), (6, 5), (7, 4), (6, 4)] {
            let size = (export.width - offset.0 - 9, export.height - offset.1 - 8);
            let crop = cut(&oriented(&sensor, orient), offset, size);
            let at = |o: [i32; 2]| denoised(crop.clone(), o);
            let origin = [base[0] + offset.0 as i32, base[1] + offset.1 as i32];
            let error = interior_diff(&at(origin), &export, offset);
            assert!(error < 1e-5, "{orient:?} {offset:?}: {error:e}");
            if offset.0 % 2 == 1 || offset.1 % 2 == 1 {
                let unshifted = interior_diff(&at(base), &export, offset);
                assert!(unshifted > 1e-3, "{orient:?} {offset:?}: {unshifted:e}");
            }
        }
    }
}
