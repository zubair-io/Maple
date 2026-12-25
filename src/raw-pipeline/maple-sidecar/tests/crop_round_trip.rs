use maple_sidecar::SidecarStore;
use raw_core::types::adjustment::{Crop, LensFrame};

const CROP_KEYS: [&str; 7] = [
    "crs:HasCrop",
    "crs:CropTop",
    "crs:CropLeft",
    "crs:CropBottom",
    "crs:CropRight",
    "crs:CropAngle",
    "crs:CropConstrainToWarp",
];

const FOREIGN: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" xmlns:lr="http://ns.adobe.com/lightroom/1.0/" crs:Exposure2012="0.5" lr:Private="kept"/></rdf:RDF></x:xmpmeta>"#;

fn saved(folder: &std::path::Path, crop: Crop) -> String {
    let path = folder.join("photo.xmp");
    let (mut store, mut document) = SidecarStore::open_sidecar(path.clone()).unwrap();
    document.model.crop = crop;
    store.save(&document).unwrap();
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn a_crop_and_its_angle_read_back_equal_through_the_render_parser() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("photo.xmp"), FOREIGN).unwrap();
    let crop = Crop {
        top: 0.1,
        left: 0.05,
        bottom: 0.9,
        right: 0.95,
        angle: 2.5,
    };
    let written = saved(folder.path(), crop);
    for key in CROP_KEYS {
        assert!(written.contains(key), "{key} missing from {written}");
    }
    assert!(written.contains(r#"crs:CropTop="0.100000""#));
    assert!(written.contains(r#"crs:CropAngle="2.500000""#));
    assert!(written.contains(r#"lr:Private="kept""#));
    let read = raw_core::xmp::parse(&written).unwrap();
    assert_eq!(read.crop, crop);
    assert_eq!(read.exposure, 0.5);
    let (_, reopened) = SidecarStore::open_sidecar(folder.path().join("photo.xmp")).unwrap();
    assert_eq!(reopened.model.crop, crop);
}

#[test]
fn a_pure_straighten_writes_the_angle_alone() {
    let folder = tempfile::tempdir().unwrap();
    let crop = Crop {
        angle: -7.25,
        ..Crop::IDENTITY
    };
    let written = saved(folder.path(), crop);
    assert!(written.contains(r#"crs:CropAngle="-7.250000""#));
    assert!(!written.contains("crs:HasCrop"));
    assert!(!written.contains("crs:CropTop"));
    assert_eq!(raw_core::xmp::parse(&written).unwrap().crop, crop);
}

#[test]
fn resetting_the_crop_removes_every_crop_key() {
    let folder = tempfile::tempdir().unwrap();
    let cropped = Crop {
        top: 0.2,
        left: 0.2,
        bottom: 0.8,
        right: 0.7,
        angle: 4.0,
    };
    assert!(saved(folder.path(), cropped).contains("crs:HasCrop"));
    let cleared = saved(folder.path(), Crop::IDENTITY);
    for key in CROP_KEYS {
        assert!(!cleared.contains(key), "{key} left in {cleared}");
    }
    assert!(raw_core::xmp::parse(&cleared).unwrap().crop.is_identity());
}

#[test]
fn reset_all_keeps_the_crop() {
    let folder = tempfile::tempdir().unwrap();
    let crop = Crop {
        top: 0.25,
        left: 0.0,
        bottom: 1.0,
        right: 0.75,
        angle: 0.0,
    };
    let path = folder.path().join("photo.xmp");
    let (mut store, mut document) = SidecarStore::open_sidecar(path.clone()).unwrap();
    document.model.crop = crop;
    document.model.exposure = 1.0;
    document.reset_develop().unwrap();
    store.save(&document).unwrap();
    let written = std::fs::read_to_string(path).unwrap();
    let read = raw_core::xmp::parse(&written).unwrap();
    assert_eq!(read.crop, crop);
    assert_eq!(read.exposure, 0.0);
}

#[test]
fn reset_keeps_the_framing_a_kept_crop_was_drawn_on_and_only_then() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("photo.xmp");
    let older = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" xmlns:papp="http://ns.justmaple.app/photo/1.0/" papp:Profile="Auto" crs:HasCrop="True" crs:CropTop="0.1" crs:CropLeft="0.1" crs:CropBottom="0.9" crs:CropRight="0.9"/></rdf:RDF></x:xmpmeta>"#;
    std::fs::write(&path, older).unwrap();
    let (mut store, mut document) = SidecarStore::open_sidecar(path.clone()).unwrap();
    document.reset_develop().unwrap();
    assert_eq!(document.model.lens_frame, LensFrame::Recorded);
    store.save(&document).unwrap();
    let written = std::fs::read_to_string(&path).unwrap();
    assert!(written.contains(r#"papp:LensFrameVersion="1""#));

    document.model.crop = Crop::default();
    document.reset_develop().unwrap();
    assert_eq!(document.model.lens_frame, LensFrame::Filled);
    store.save(&document).unwrap();
    assert!(!std::fs::read_to_string(&path)
        .unwrap()
        .contains("LensFrameVersion"));
}
