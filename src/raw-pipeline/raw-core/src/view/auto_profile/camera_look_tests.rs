use super::*;
use crate::pipeline::{
    fit_auto_profile_from_raw, render_from_raw_with_auto_fit, RawInput, RenderQuality,
};
use crate::test_support::synth_dng::SyntheticGreyDng;
use crate::types::adjustment::Profile;
use crate::xmp::AdjustmentModel;

const LX2: (&str, &str) = ("Panasonic", "DMC-LX2");

/// A preview-less grey frame well under mid-gray, as a night shot is.
fn dark_frame(body: (&'static str, &'static str)) -> Vec<u8> {
    SyntheticGreyDng {
        linear_value: 0.02,
        body: Some(body),
        ..SyntheticGreyDng::default()
    }
    .write_to_bytes()
}

fn render(source: RawInput<'_>, bytes: &[u8], profile: Profile) -> (u8, Option<AutoFitOutcome>) {
    let raw = crate::decode::decode_bytes(bytes, "dng").expect("synthetic decode");
    let model = AdjustmentModel {
        profile,
        ..AdjustmentModel::default()
    };
    let (w, h, rgb, fit) = render_from_raw_with_auto_fit(
        &raw,
        &model,
        RenderQuality::Preview,
        Some(source),
        Some(64),
        None,
    )
    .expect("synthetic render");
    let centre = ((h / 2 * w + w / 2) * 3 + 1) as usize;
    (rgb[centre], fit)
}

#[test]
fn a_body_without_previews_renders_with_its_measured_look() {
    let bytes = dark_frame(LX2);
    let directory = tempfile::tempdir().expect("temp dir");
    let path = directory.path().join("lx2.dng");
    std::fs::write(&path, &bytes).expect("write synthetic DNG");
    let from_bytes = RawInput::Bytes {
        bytes: &bytes,
        ext: "dng",
    };
    assert!(auto_applies(&path));
    assert!(auto_applies_from_bytes(&bytes, "dng"));

    let (auto, fit) = render(from_bytes, &bytes, Profile::Auto);
    assert_eq!(fit, Some(AutoFitOutcome::Applied));
    assert_eq!(
        render(RawInput::Path(&path), &bytes, Profile::Auto),
        (auto, fit)
    );
    let (neutral, _) = render(from_bytes, &bytes, Profile::Neutral);
    assert!(
        neutral > 100 && auto < 60,
        "a dark frame must stay dark, not be lifted to mid-gray: Auto {auto}, Neutral {neutral}"
    );

    let raw = crate::decode::decode_bytes(&bytes, "dng").expect("synthetic decode");
    let (curve, lut) = fit_auto_profile_from_raw(
        &raw,
        &AdjustmentModel::default(),
        RenderQuality::Preview,
        from_bytes,
    )
    .expect("the GPU hosts get the same look");
    assert!(curve.is_none());
    assert_eq!(lut.expect("look LUT").data, LOOKS[0].lut().data);
}

#[test]
fn a_body_without_a_measured_look_still_renders_as_neutral() {
    let bytes = dark_frame(("Panasonic", "DMC-LX0"));
    let source = RawInput::Bytes {
        bytes: &bytes,
        ext: "dng",
    };
    assert!(!auto_applies_from_bytes(&bytes, "dng"));
    let (auto, fit) = render(source, &bytes, Profile::Auto);
    assert_eq!(fit, Some(AutoFitOutcome::NoPreview));
    assert_eq!(auto, render(source, &bytes, Profile::Neutral).0);
}

#[test]
fn every_look_keeps_black_white_and_grey_and_rises_steadily() {
    for look in &LOOKS {
        let lut = look.lut();
        assert_eq!(lut.sample([0.0; 3]), [0.0; 3]);
        assert_eq!(lut.sample([1.0; 3]), [1.0; 3]);
        let mut previous = -1.0;
        for step in 0..=256 {
            let [r, g, b] = lut.sample([step as f32 / 256.0; 3]);
            assert!((r - g).abs() < 1e-4 && (b - g).abs() < 1e-4);
            assert!(g > previous, "{} flat or falling at {step}", look.model);
            previous = g;
        }
    }
}

#[test]
fn unreadable_sources_have_no_look() {
    assert!(!auto_applies(Path::new("/nonexistent/lx2.raw")));
    assert!(!auto_applies_from_bytes(b"not a raw file", "raw"));
}
