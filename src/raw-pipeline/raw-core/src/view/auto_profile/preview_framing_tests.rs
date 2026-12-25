use super::*;
use crate::view::auto_profile::preview::JpegColorSpace;

const WIDTH: usize = 480;
const HEIGHT: usize = 360;

fn scene(u: f64, v: f64) -> [f64; 3] {
    let texture = 0.12 * (41. * u + 17. * v).sin() + 0.1 * (23. * v - 37. * u).cos();
    [0.5 + texture, 0.45 + texture, 0.4 + 0.8 * texture]
}

fn develop() -> Vec<f32> {
    (0..WIDTH * HEIGHT)
        .flat_map(|i| {
            scene(
                ((i % WIDTH) as f64 + 0.5) / WIDTH as f64,
                ((i / WIDTH) as f64 + 0.5) / HEIGHT as f64,
            )
        })
        .map(|v| v as f32)
        .collect()
}

fn preview(scale: f64) -> ExtractedPreview {
    let map = |p: u32, edge: u32| 0.5 + ((f64::from(p) + 0.5) / f64::from(edge) - 0.5) * scale;
    let image = image::RgbImage::from_fn(320, 240, |x, y| {
        image::Rgb(scene(map(x, 320), map(y, 240)).map(|v| (v.powi(2) * 255.).round() as u8))
    });
    ExtractedPreview {
        image: image::DynamicImage::ImageRgb8(image),
        color_space: JpegColorSpace::SRgb,
    }
}

#[test]
fn a_zoomed_preview_crops_the_develop_to_the_view_it_shows() {
    let pixels = develop();
    for orientation in [ExifOrientation::Normal, ExifOrientation::Rotate90] {
        let view = shared_view(&pixels, WIDTH, HEIGHT, orientation, &preview(0.9))
            .expect("a zoomed preview");
        assert!(view.width.abs_diff(432) <= 1 && view.height.abs_diff(324) <= 1);
        assert_eq!(view.pixels.len(), view.width * view.height * 3);
        let (left, top) = ((WIDTH - view.width) / 2, (HEIGHT - view.height) / 2);
        let first = (top * WIDTH + left) * 3;
        assert_eq!(view.pixels[..3], pixels[first..first + 3]);
    }
}

#[test]
fn a_preview_of_the_whole_frame_is_not_cropped() {
    let pixels = develop();
    for scale in [1., 0.98] {
        assert!(shared_view(
            &pixels,
            WIDTH,
            HEIGHT,
            ExifOrientation::Normal,
            &preview(scale)
        )
        .is_none());
    }
}
