use maple_sidecar::{controls::Control, SidecarStore};
use raw_core::types::adjustment::LensProfileEnable;

#[test]
fn the_lens_switch_and_scales_round_trip_and_defaults_are_absent() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("lens.xmp");
    let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
    doc.model.lens_profile_enable = LensProfileEnable::Off;
    Control::LensDistortion.set(&mut doc.model, 40.0).unwrap();
    Control::LensVignetting.set(&mut doc.model, 0.0).unwrap();
    store.save(&doc).unwrap();
    let xml = std::fs::read_to_string(&path).unwrap();
    assert!(xml.contains(r#"crs:LensProfileEnable="0""#));
    assert!(xml.contains(r#"crs:LensProfileDistortionScale="40""#));
    assert!(xml.contains(r#"crs:LensProfileVignettingScale="0""#));
    assert!(!xml.contains("crs:LensProfileChromaticAberrationScale"));

    let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
    assert_eq!(doc.model.lens_profile_enable, LensProfileEnable::Off);
    assert_eq!(doc.model.lens_correction_distortion, 40.0);
    assert_eq!(doc.model.lens_correction_vignetting, 0.0);
    doc.model.lens_profile_enable = LensProfileEnable::On;
    Control::LensDistortion.set(&mut doc.model, 100.0).unwrap();
    Control::LensVignetting.set(&mut doc.model, 100.0).unwrap();
    store.save(&doc).unwrap();
    assert!(!std::fs::read_to_string(&path)
        .unwrap()
        .contains("crs:LensProfile"));
}
