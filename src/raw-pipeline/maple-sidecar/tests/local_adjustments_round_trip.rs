use maple_sidecar::SidecarStore;
use raw_core::types::{LocalAdjustment, PartialAdjustments, Point2};

fn point(x: f32, y: f32) -> Point2 {
    Point2 { x, y }
}

fn layers() -> Vec<LocalAdjustment> {
    let darker = PartialAdjustments {
        exposure: Some(-0.75),
        ..PartialAdjustments::default()
    };
    let warmer = PartialAdjustments {
        temperature: Some(12.0),
        ..PartialAdjustments::default()
    };
    vec![
        LocalAdjustment::radial(point(0.5, 0.5), point(0.25, 0.125), warmer),
        LocalAdjustment::linear(point(0.5, 0.1), point(0.5, 0.6), darker),
    ]
}

#[test]
fn layers_round_trip_in_order_and_a_cleared_stack_leaves_no_container() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("masks.xmp");
    let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
    doc.model.local_adjustments = layers();
    store.save(&doc).unwrap();
    let (mut store, mut reopened) = SidecarStore::open_sidecar(path.clone()).unwrap();
    assert_eq!(reopened.model.local_adjustments, layers());

    reopened.model.local_adjustments.remove(0);
    store.save(&reopened).unwrap();
    let (mut store, mut reopened) = SidecarStore::open_sidecar(path.clone()).unwrap();
    assert_eq!(reopened.model.local_adjustments, layers()[1..]);

    reopened.model.local_adjustments.clear();
    store.save(&reopened).unwrap();
    let xml = std::fs::read_to_string(&path).unwrap();
    assert!(!xml.contains("BasedCorrections"), "got: {xml}");
    let (_, reopened) = SidecarStore::open_sidecar(path).unwrap();
    assert!(reopened.model.local_adjustments.is_empty());
}

#[test]
fn an_unrelated_edit_keeps_the_authored_mask_bytes_and_a_mask_edit_keeps_lightroom_paint() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("kept.xmp");
    let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
    doc.model.local_adjustments = layers();
    store.save(&doc).unwrap();
    let paint = "<crs:PaintBasedCorrections><rdf:Seq><rdf:li><rdf:Description crs:What=\"Correction\"/></rdf:li></rdf:Seq></crs:PaintBasedCorrections>";
    let authored = std::fs::read_to_string(&path).unwrap().replace(
        "<crs:GradientBasedCorrections>",
        &format!("{paint}\n<crs:GradientBasedCorrections>"),
    );
    std::fs::write(&path, &authored).unwrap();
    let block = |xml: &str| {
        let start = xml.find("<crs:GradientBasedCorrections>").unwrap();
        let end = xml.find("</crs:CircularGradientBasedCorrections>").unwrap();
        xml[start..end].to_owned()
    };

    let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
    doc.model.exposure = 0.5;
    store.save(&doc).unwrap();
    let saved = std::fs::read_to_string(&path).unwrap();
    assert_eq!(block(&saved), block(&authored));

    doc.model.local_adjustments.pop();
    store.save(&doc).unwrap();
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains(paint));
    assert!(!saved.contains("<crs:GradientBasedCorrections>"));
    let (_, reopened) = SidecarStore::open_sidecar(path).unwrap();
    assert_eq!(reopened.model.local_adjustments, layers()[..1]);
}
