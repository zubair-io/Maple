//! The editor's develop of an ordinary picture ends on the geometry its export
//! ends on (#6932). Both start from the same decoded pixels here, so what is
//! left between them is the export's dither: one level.

use crate::develop_non_raw;
use raw_core::pipeline::{decode_raster_base, render_export_raster, ExportDepth, ExportPixels};
use raw_core::view::encode::TargetPrimaries;

const WIDTH: u32 = 151;
const HEIGHT: u32 = 97;
/// Edges that fall between pixels.
const CROP: &str = r#"crs:HasCrop="True" crs:CropTop="0.1003" crs:CropLeft="0.13" crs:CropBottom="0.7707" crs:CropRight="0.8301""#;
const PERSPECTIVE: &str =
    r#"crs:PerspectiveVertical="30" crs:PerspectiveHorizontal="-12" crs:PerspectiveRotate="2""#;

fn xmp(edits: &str) -> String {
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" {edits}/></rdf:RDF></x:xmpmeta>"#
    )
}

fn cases() -> Vec<(&'static str, String)> {
    let straightened = r#"crs:HasCrop="True" crs:CropTop="0" crs:CropLeft="0" crs:CropBottom="1" crs:CropRight="1" crs:CropAngle="3.5""#;
    vec![
        ("unedited", String::new()),
        ("crop", CROP.to_string()),
        ("straightened", straightened.to_string()),
        ("quarter turn", format!(r#"{CROP} crs:CropAngle="90""#)),
        ("perspective", PERSPECTIVE.to_string()),
        (
            "edited",
            format!(
                r#"{CROP} crs:CropAngle="-4.2" {PERSPECTIVE} crs:Exposure2012="0.4" crs:Vibrance="20" crs:PostCropVignetteAmount="-40""#
            ),
        ),
        (
            "all three",
            format!(r#"{CROP} crs:CropAngle="-4.2" {PERSPECTIVE}"#),
        ),
    ]
}

/// Every pixel differs from its neighbours, so a shift by one shows.
fn encoded(format: image::ImageFormat) -> Vec<u8> {
    let picture = image::RgbImage::from_fn(WIDTH, HEIGHT, |x, y| {
        image::Rgb([
            (30 + x) as u8,
            (40 + 2 * y) as u8,
            (60 + (x * 7 + y * 13) % 120) as u8,
        ])
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut bytes, format).expect("encode");
    bytes.into_inner()
}

#[test]
fn an_ordinary_picture_is_framed_as_its_export() {
    for format in [image::ImageFormat::Jpeg, image::ImageFormat::Png] {
        let bytes = encoded(format);
        let (w, h, rgba) =
            decode_raster_base(&bytes, u32::MAX, raw_core::CancelToken::never()).unwrap();
        for (name, edits) in cases() {
            let xmp = xmp(&edits);
            let edited = develop_non_raw(&rgba, w, h, Some(xmp.clone()))
                .unwrap_or_else(|_| panic!("develop"));
            let model = crate::mask_registry::parse_model(Some(&xmp)).unwrap();
            let (ew, eh, pixels) = render_export_raster(
                &bytes,
                &model,
                None,
                TargetPrimaries::Srgb,
                ExportDepth::Eight,
                None,
            )
            .unwrap();
            let ExportPixels::Eight(exported) = pixels else {
                panic!("asked for eight bits")
            };
            let what = format!("{format:?}, {name}");
            assert_eq!((edited.width(), edited.height()), (ew, eh), "{what}");
            // The host places the photo by the whole frame.
            assert_eq!(
                (edited.full_width(), edited.full_height()),
                (w, h),
                "{what}"
            );
            let rgb = edited.rgb();
            assert_eq!(rgb.len(), exported.len(), "{what}");
            let worst = rgb.iter().zip(&exported).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(worst <= Some(1), "{what}: off by {worst:?} levels");
        }
    }
}

#[test]
fn a_crop_cuts_whole_pixels_out_of_the_uncropped_picture() {
    let bytes = encoded(image::ImageFormat::Png);
    let (w, h, rgba) =
        decode_raster_base(&bytes, u32::MAX, raw_core::CancelToken::never()).unwrap();
    let whole = develop_non_raw(&rgba, w, h, Some(xmp("")))
        .unwrap_or_else(|_| panic!("develop"))
        .rgb();
    let cut = develop_non_raw(&rgba, w, h, Some(xmp(CROP))).unwrap_or_else(|_| panic!("develop"));
    // 0.13 x 151 = 19.6, 0.8301 x 151 = 125.3, 0.1003 x 97 = 9.7, 0.7707 x 97 = 74.8
    let (left, right, top, bottom) = (20, 125, 10, 75);
    assert_eq!((cut.width(), cut.height()), (right - left, bottom - top));
    let expected: Vec<u8> = (top..bottom)
        .flat_map(|y| {
            let at = |x: u32| ((y * w + x) * 3) as usize;
            whole[at(left)..at(right)].iter().copied()
        })
        .collect();
    assert!(cut.rgb() == expected);
}
