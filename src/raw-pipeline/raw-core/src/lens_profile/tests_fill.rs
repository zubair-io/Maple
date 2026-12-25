use super::*;
use crate::{
    image::ColorSpace,
    lens_profile::{
        apply_windowed_cancellable,
        lensfun::tests_auto::sony,
        model::{Frame, Perspective},
        reach_px,
    },
    CancelToken, Image,
};

fn calibration(k1: f64) -> Calibration {
    Calibration {
        distortion: Some(Perspective {
            frame: Frame {
                focal: [1.0; 2],
                center: [0.5; 2],
            },
            radial: [k1, 0.0, 0.0],
            radial_odd: [0.0; 2],
            tangential: [0.0; 2],
            scale: 1.0,
        }),
        ca: None,
        vignette: None,
        mean_error: 0.0,
    }
}

const FULL: LensCorrectionScales = LensCorrectionScales::FULL;

fn area() -> ActiveAreaRect {
    ActiveAreaRect::full(600, 400)
}

fn farthest_outside(calibration: &Calibration, fill: Fill, edges: [f64; 4]) -> f64 {
    border(edges)
        .map(|point| source(calibration, FULL, fill, 600.0, 400.0, point, 1))
        .flat_map(|[x, y]| [-x, x - 599.0, -y, y - 399.0])
        .fold(f64::MIN, f64::max)
}

#[test]
fn the_zoom_is_the_gentlest_that_reads_only_recorded_pixels() {
    let calibration = calibration(0.1);
    let edges = visible_edges(area(), None);
    assert!(farthest_outside(&calibration, Fill::NONE, edges) > 5.0);
    let fill = Fill::for_frame(&calibration, area(), None, FULL);
    let outside = farthest_outside(&calibration, fill, edges);
    assert!((-0.01..=0.0).contains(&outside), "{outside}");
}

#[test]
fn nothing_moves_unless_distortion_reaches_outside() {
    let inward = calibration(-0.1);
    assert_eq!(Fill::for_frame(&inward, area(), None, FULL), Fill::NONE);
    let outward = calibration(0.1);
    let off = LensCorrectionScales {
        distortion: 0.0,
        ..FULL
    };
    assert_eq!(Fill::for_frame(&outward, area(), None, off), Fill::NONE);
}

#[test]
fn the_zoom_follows_the_distortion_amount() {
    let outward = calibration(0.1);
    let at = |distortion| {
        Fill::for_frame(
            &outward,
            area(),
            None,
            LensCorrectionScales { distortion, ..FULL },
        )
        .scale
    };
    assert!(at(0.001) > 0.999);
    assert!(at(0.001) > at(0.5) && at(0.5) > at(1.0));
}

#[test]
fn hidden_sensor_margins_need_no_zoom() {
    let visible = CropRect {
        x: 40,
        y: 30,
        w: 520,
        h: 340,
    };
    let outward = calibration(0.1);
    assert_eq!(
        Fill::for_frame(&outward, area(), Some(visible), FULL),
        Fill::NONE
    );
}

#[test]
fn a_tile_reads_what_the_whole_picture_reads() {
    let outward = calibration(0.1);
    let fill = Fill::for_frame(&outward, area(), None, FULL);
    let mut whole = Image::new(600, 400, ColorSpace::CameraNativeLinearRgb);
    for (i, pixel) in whole.pixels.iter_mut().enumerate() {
        *pixel = [(i % 600) as f32, (i / 600) as f32, (i % 97) as f32];
    }
    let (left, top, w, h) = (0usize, 150usize, 200usize, 200usize);
    let mut tile = Image::new(w as u32, h as u32, ColorSpace::CameraNativeLinearRgb);
    for y in 0..h {
        let start = (top + y) * 600 + left;
        tile.pixels[y * w..(y + 1) * w].copy_from_slice(&whole.pixels[start..start + w]);
    }
    let correct = |image: &mut Image, origin| {
        apply_windowed_cancellable(
            image,
            &outward,
            area(),
            (FULL, fill),
            (origin, (600, 400)),
            CancelToken::never(),
        )
        .unwrap()
    };
    correct(&mut whole, (0, 0));
    correct(&mut tile, (left as u32, top as u32));
    let pad = reach_px(&outward, area(), (FULL, fill));
    assert!(pad < 90, "{pad}");
    for y in pad..h - pad {
        for x in 0..w - pad {
            assert_eq!(
                tile.pixels[y * w + x],
                whole.pixels[(top + y) * 600 + left + x]
            );
        }
    }
}

#[test]
fn a_raw_zooms_only_in_the_current_framing() {
    use crate::{lens_profile, types::adjustment::LensFrame, AdjustmentModel};
    let mut raw = sony();
    raw.focal_length = Some(70.0);
    let filled = AdjustmentModel::default();
    let recorded = AdjustmentModel {
        lens_frame: LensFrame::Recorded,
        ..AdjustmentModel::default()
    };
    assert!(lens_profile::zooms_to_fill(&raw, &filled));
    assert!(
        lens_profile::reach_for_raw(&raw, &filled, 1)
            >= lens_profile::reach_for_raw(&raw, &recorded, 1)
    );
}
