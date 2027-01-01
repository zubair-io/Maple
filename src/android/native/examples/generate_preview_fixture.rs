//! Generate the committed DNG whose camera preview the Android device test reads in place.
fn main() {
    let (width, height) = (960, 640);
    let rgb = image::RgbImage::from_fn(width, height, |x, y| {
        image::Rgb([(x * 255 / width) as u8, (y * 255 / height) as u8, 90])
    });
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 60)
        .encode_image(&rgb)
        .unwrap();
    let bytes =
        raw_core::test_support::synth_dng_preview::dng_with_jpeg_preview(&jpeg, width, height);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../test-fixtures/android/camera-preview.dng");
    std::fs::write(path, bytes).unwrap();
}
