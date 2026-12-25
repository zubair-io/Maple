use super::*;

fn sidecar(attributes: &str) -> String {
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" {attributes}/></rdf:RDF></x:xmpmeta>"#
    )
}

const MAPLE: &str = r#"xmlns:papp="http://ns.justmaple.app/photo/1.0/""#;
const CROP: &str = r#"crs:HasCrop="True" crs:CropTop="0.1" crs:CropLeft="0.1" crs:CropBottom="0.9" crs:CropRight="0.9""#;

fn frame(attributes: &str) -> LensFrame {
    parse(&sidecar(attributes)).unwrap().lens_frame
}

#[test]
fn an_older_maple_crop_keeps_the_framing_it_was_drawn_on() {
    assert_eq!(frame(&format!("{MAPLE} {CROP}")), LensFrame::Recorded);
    assert_eq!(
        frame(&format!(r#"{MAPLE} {CROP} papp:LensFrameVersion="2""#)),
        LensFrame::Filled
    );
}

#[test]
fn a_photo_with_nothing_placed_on_it_takes_the_current_framing() {
    assert_eq!(frame(MAPLE), LensFrame::Filled);
    assert_eq!(
        frame(&format!(r#"{MAPLE} crs:Exposure2012="1""#)),
        LensFrame::Filled
    );
    assert_eq!(frame(CROP), LensFrame::Filled);
}

#[test]
fn an_older_framing_stays_when_its_crop_is_lifted_for_a_moment() {
    let mut model = parse(&sidecar(&format!("{MAPLE} {CROP}"))).unwrap();
    model.crop = crate::xmp::Crop::IDENTITY;
    let written = serialize(&model);
    assert!(written.contains(r#"papp:LensFrameVersion="1""#));
    assert_eq!(frame(&format!("{MAPLE}{written}")), LensFrame::Recorded);
}

#[test]
fn an_unedited_photo_says_nothing_about_framing() {
    assert!(!serialize(&AdjustmentModel::default()).contains("LensFrameVersion"));
}

#[test]
fn an_unknown_framing_is_refused() {
    assert!(parse(&sidecar(&format!(r#"{MAPLE} papp:LensFrameVersion="3""#))).is_err());
}
