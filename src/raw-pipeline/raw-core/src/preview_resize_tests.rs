use super::{resize_exact_triangle, resize_long_edge};

#[test]
fn resize_long_edge_never_upscales() {
    let img = image::DynamicImage::new_rgb8(10, 20);
    let resized = resize_long_edge(img, 1000);
    assert_eq!(resized.dimensions(), (10, 20));
}

fn rippled(w: u32, h: u32) -> image::RgbImage {
    image::RgbImage::from_fn(w, h, |x, y| {
        let ripple = ((x as f32 * 0.37).sin() * (y as f32 * 0.21).cos() * 60.0) as i32;
        image::Rgb(
            [
                (x * 255 / w) as i32 + ripple,
                (y * 255 / h) as i32 - ripple,
                ((x ^ y) & 0xff) as i32,
            ]
            .map(|v| v.clamp(0, 255) as u8),
        )
    })
}

fn image_crate_triangle(source: &image::DynamicImage, w: u32, h: u32) -> image::RgbImage {
    source
        .resize_exact(w, h, image::imageops::FilterType::Triangle)
        .into_rgb8()
}

#[test]
fn rgb8_resize_stays_within_one_code_value_of_the_image_crate_filter() {
    for ((w, h), max_px, expected) in [
        ((1501, 997), 512, (512, 340)),
        ((997, 1501), 512, (340, 512)),
        ((3000, 2000), 128, (128, 85)),
        ((1300, 1280), 1280, (1280, 1260)),
    ] {
        let source = image::DynamicImage::ImageRgb8(rippled(w, h));
        let reference = image_crate_triangle(&source, expected.0, expected.1);
        let resized = resize_long_edge(source, max_px);
        assert_eq!(resized.dimensions(), expected, "{w}x{h} to {max_px}");
        let worst = max_difference(resized.as_raw(), reference.as_raw());
        assert!(worst <= 1, "{w}x{h} to {max_px}: off by {worst}");
    }
}

#[test]
fn other_layouts_resize_exactly_as_the_image_crate_filter_does() {
    let rgb = rippled(1501, 997);
    let float = image::DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(1501, 997, |x, y| {
        image::Rgb(rgb.get_pixel(x, y).0.map(|v| f32::from(v) / 16.0))
    }));
    let layouts = [
        image::DynamicImage::ImageRgb16(image::DynamicImage::ImageRgb8(rgb.clone()).to_rgb16()),
        image::DynamicImage::ImageLuma8(image::DynamicImage::ImageRgb8(rgb.clone()).to_luma8()),
        image::DynamicImage::ImageRgba8(image::DynamicImage::ImageRgb8(rgb.clone()).to_rgba8()),
        float,
    ];
    for source in layouts {
        let layout = source.color();
        let reference = image_crate_triangle(&source, 512, 340);
        assert!(resize_long_edge(source, 512) == reference, "{layout:?}");
    }
}

#[test]
fn an_image_within_the_limit_keeps_its_pixels() {
    let rgb = rippled(40, 30);
    let kept = resize_long_edge(image::DynamicImage::ImageRgb8(rgb.clone()), 40);
    assert!(kept == rgb);
}

fn max_difference(a: &[u8], b: &[u8]) -> i32 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(&a, &b)| (i32::from(a) - i32::from(b)).abs())
        .max()
        .unwrap_or(0)
}

#[test]
fn resize_long_edge_caps_and_preserves_aspect() {
    let img = image::DynamicImage::new_rgb8(2000, 1000);
    let resized = resize_long_edge(img, 500);
    let (w, h) = resized.dimensions();
    assert_eq!(w, 500);
    assert_eq!(h, 250);
}

#[test]
fn exact_resize_keeps_the_layout_and_matches_the_image_crate_filter() {
    let rgb = image::DynamicImage::ImageRgb8(rippled(1501, 997));
    for (w, h) in [(700, 466), (192, 128), (640, 97), (1501, 997)] {
        let reference = image_crate_triangle(&rgb, w, h);
        let image::DynamicImage::ImageRgb8(resized) = resize_exact_triangle(&rgb, w, h) else {
            panic!("8-bit RGB stays 8-bit RGB");
        };
        assert_eq!(resized.dimensions(), (w, h));
        assert!(max_difference(resized.as_raw(), reference.as_raw()) <= 1);
    }
    assert!(resize_exact_triangle(&rgb, 1501, 997) == rgb);
    let wide = image::DynamicImage::ImageRgb16(rgb.to_rgb16());
    let resized = resize_exact_triangle(&wide, 700, 466);
    assert!(resized == wide.resize_exact(700, 466, image::imageops::FilterType::Triangle));
}
