use maple_sidecar::controls::{Control, Group};
use maple_sidecar::SidecarStore;
use raw_core::xmp::parse_namespaced;
use std::fs;

#[test]
fn richness_preserves_other_color_edits_and_resets_to_an_absent_key() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("photo.xmp");
    let (_, mut fresh) = SidecarStore::open_sidecar(path.clone()).unwrap();
    let control = Control::Richness;
    assert_eq!(control.group(), Group::Color);
    assert_eq!(control.spec().range, (-100.0, 100.0));
    assert_eq!(control.spec().default_f32, 0.0);
    assert_eq!(control.step(), 1.0);
    assert_eq!(control.xmp(), "papp:Richness");
    for invalid in [-101.0, 101.0, f32::NAN] {
        assert!(control.set(&mut fresh.model, invalid).is_err());
    }
    assert_eq!(control.get(&fresh.model), 0.0);
    Control::Vibrance.set(&mut fresh.model, -13.0).unwrap();
    Control::Saturation.set(&mut fresh.model, 15.0).unwrap();
    fs::write(&path, fresh.serialize().unwrap()).unwrap();
    for (value, expected) in [
        (-100.0, -100.0),
        (100.0, 100.0),
        (-37.25, -37.25),
        (-0.125, -0.13),
        (0.125, 0.13),
        (-0.005, -0.01),
        (0.005, 0.01),
        (-0.004, 0.0),
        (0.004, 0.0),
        (0.0, 0.0),
    ] {
        let (mut store, mut document) = SidecarStore::open_sidecar(path.clone()).unwrap();
        control.set(&mut document.model, value).unwrap();
        store.save(&document).unwrap();
        let xml = fs::read_to_string(&path).unwrap();
        if expected == 0.0 {
            assert!(!xml.contains("papp:Richness"));
        } else {
            assert!(xml.contains(&format!(r#"papp:Richness="{expected}""#)));
        }
        assert_eq!(parse_namespaced(&xml).unwrap().richness, expected);
        let (_, read) = SidecarStore::open_sidecar(path.clone()).unwrap();
        assert_eq!(read.model.richness, expected);
        assert_eq!(read.model.vibrance, -13.0);
        assert_eq!(read.model.saturation, 15.0);
    }
}
