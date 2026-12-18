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

const LIGHTROOM_SUBJECT: &str = r#"<rdf:li>
            <rdf:Description crs:What="Correction" crs:CorrectionAmount="1" crs:CorrectionActive="True" crs:LocalExposure2012="1">
              <crs:CorrectionMasks>
                <rdf:Seq>
                  <rdf:li crs:What="Mask/Image" crs:MaskSubType="0" crs:MaskValue="1" crs:MaskDigest="lightroomownsubjectmaskdigest"/>
                </rdf:Seq>
              </crs:CorrectionMasks>
            </rdf:Description>
          </rdf:li>"#;

fn authored(container: &str) -> String {
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description rdf:about=""
      xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
      crs:Version="15.0">
      <{container}>
        <rdf:Seq>
          {LIGHTROOM_SUBJECT}
        </rdf:Seq>
      </{container}>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>
"#
    )
}

#[test]
fn a_correction_maple_cannot_read_survives_every_mask_edit() {
    for container in [
        "crs:MaskGroupBasedCorrections",
        "crs:GradientBasedCorrections",
    ] {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("lightroom.xmp");
        std::fs::write(&path, authored(container)).unwrap();
        let kept = |step: &str| {
            let xml = std::fs::read_to_string(&path).unwrap();
            assert!(xml.contains(LIGHTROOM_SUBJECT), "{container} {step}: {xml}");
            assert_eq!(xml.matches(&format!("<{container}>")).count(), 1, "{step}");
        };

        let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
        assert!(doc.model.local_adjustments.is_empty());
        doc.model.local_adjustments = layers();
        store.save(&doc).unwrap();
        kept("added");
        let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
        assert_eq!(doc.model.local_adjustments, layers());

        doc.model.local_adjustments.remove(0);
        store.save(&doc).unwrap();
        kept("edited");
        let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
        assert_eq!(doc.model.local_adjustments, layers()[1..]);

        doc.model.local_adjustments.clear();
        store.save(&doc).unwrap();
        kept("cleared");
        let (_, doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
        assert!(doc.model.local_adjustments.is_empty());
    }
}

#[test]
fn a_document_with_rdf_as_its_default_namespace_takes_masks() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("default.xmp");
    std::fs::write(
        &path,
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <RDF xmlns="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:Version="15.0"/>
  </RDF>
</x:xmpmeta>
"#,
    )
    .unwrap();
    let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
    doc.model.local_adjustments = layers();
    store.save(&doc).unwrap();
    let xml = std::fs::read_to_string(&path).unwrap();
    assert!(xml.contains("<Seq>") && !xml.contains("rdf:"), "got: {xml}");
    let (_, reopened) = SidecarStore::open_sidecar(path).unwrap();
    assert_eq!(reopened.model.local_adjustments, layers());
}

/// A field Maple has no model for, on a gradient it does read.
const MOIRE: &str = "crs:LocalMoire=\"0.35\"";

fn with_moire(path: &std::path::Path) {
    let xml = std::fs::read_to_string(path).unwrap();
    let gradient = xml.find("<crs:GradientBasedCorrections>").unwrap();
    let what = xml[gradient..].find("crs:What=\"Correction\"").unwrap() + gradient;
    let authored = format!("{}{MOIRE} {}", &xml[..what], &xml[what..]);
    std::fs::write(path, authored).unwrap();
}

#[test]
fn a_field_maple_does_not_model_survives_edits_to_the_other_masks() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("moire.xmp");
    let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
    doc.model.local_adjustments = vec![layers()[1].clone()];
    store.save(&doc).unwrap();
    with_moire(&path);

    let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
    assert_eq!(doc.model.local_adjustments, layers()[1..]);
    doc.model.local_adjustments.push(layers()[0].clone());
    store.save(&doc).unwrap();
    let xml = std::fs::read_to_string(&path).unwrap();
    assert!(xml.contains(MOIRE), "got: {xml}");

    let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
    let expected = vec![layers()[1].clone(), layers()[0].clone()];
    assert_eq!(doc.model.local_adjustments, expected, "got: {xml}");
    doc.model.local_adjustments[1].adjustments.exposure = Some(0.5);
    doc.model.local_adjustments.insert(0, layers()[0].clone());
    store.save(&doc).unwrap();
    let xml = std::fs::read_to_string(&path).unwrap();
    assert!(xml.contains(MOIRE), "got: {xml}");
    assert!(xml.contains("papp:LayerOrder=\"1\""), "got: {xml}");
    let wanted = doc.model.local_adjustments.clone();
    let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
    assert_eq!(doc.model.local_adjustments, wanted);

    doc.model.local_adjustments[1].adjustments.exposure = Some(-1.0);
    store.save(&doc).unwrap();
    let xml = std::fs::read_to_string(&path).unwrap();
    assert!(xml.contains(MOIRE), "got: {xml}");
    assert!(xml.contains("crs:LocalExposure2012=\"-1"), "got: {xml}");
    assert_eq!(
        xml.matches("papp:LayerOrder=\"1\"").count(),
        1,
        "got: {xml}"
    );
    let (mut store, mut reopened) = SidecarStore::open_sidecar(path.clone()).unwrap();
    assert_eq!(
        reopened.model.local_adjustments,
        doc.model.local_adjustments
    );

    reopened.model.local_adjustments.remove(1);
    reopened
        .model
        .local_adjustments
        .push(LocalAdjustment::linear(
            point(0.1, 0.1),
            point(0.9, 0.9),
            layers()[0].adjustments.clone(),
        ));
    store.save(&reopened).unwrap();
    let xml = std::fs::read_to_string(&path).unwrap();
    assert!(xml.contains("<crs:GradientBasedCorrections>"), "got: {xml}");
    assert!(
        !xml.contains(MOIRE),
        "a new mask takes nothing from a deleted one"
    );
}

#[test]
fn an_empty_self_closing_list_takes_new_masks_inside_it() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("empty.xmp");
    std::fs::write(
        &path,
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description rdf:about=""
      xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/">
      <crs:GradientBasedCorrections><rdf:Seq/></crs:GradientBasedCorrections>
      <crs:CircularGradientBasedCorrections>
        <rdf:Seq/>
      </crs:CircularGradientBasedCorrections>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>
"#,
    )
    .unwrap();
    let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
    assert!(doc.model.local_adjustments.is_empty());
    doc.model.local_adjustments = layers();
    store.save(&doc).unwrap();
    let (_, reopened) = SidecarStore::open_sidecar(path.clone()).unwrap();
    assert_eq!(reopened.model.local_adjustments, layers());
    let xml = std::fs::read_to_string(&path).unwrap();
    assert!(!xml.contains("<rdf:Seq/>"));
}

fn legacy(path: &std::path::Path) {
    let json = r#"[{"mask":{"type":"linear","start":[0.0,0.0],"end":[1.0,0.0],"feather":0.5},"adjustments":{"exposure":1.0}}]"#;
    let doc = format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description rdf:about=""
      xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
      xmlns:papp="http://ns.justmaple.app/1.0/"
      crs:Version="11.0"
      papp:LocalAdjustments="{}">
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>
"#,
        json.replace('"', "&quot;")
    );
    std::fs::write(path, doc).unwrap();
}

#[test]
fn a_list_kept_in_the_older_attribute_moves_out_of_it_when_it_changes() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("legacy.xmp");
    legacy(&path);
    let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
    assert_eq!(doc.model.local_adjustments.len(), 1);
    doc.model.local_adjustments[0].adjustments.exposure = Some(0.5);
    store.save(&doc).unwrap();
    let xml = std::fs::read_to_string(&path).unwrap();
    assert!(!xml.contains("papp:LocalAdjustments"), "got: {xml}");
    let (_, reopened) = SidecarStore::open_sidecar(path.clone()).unwrap();
    assert_eq!(
        reopened.model.local_adjustments,
        doc.model.local_adjustments
    );

    legacy(&path);
    let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
    doc.model.local_adjustments.clear();
    store.save(&doc).unwrap();
    let (_, reopened) = SidecarStore::open_sidecar(path).unwrap();
    assert!(reopened.model.local_adjustments.is_empty());
}

#[test]
fn a_mask_edit_spells_rdf_as_its_own_description_does() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("aliases.xmp");
    let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
    doc.model.local_adjustments = layers();
    store.save(&doc).unwrap();
    let second =
        "<q:Description xmlns:q=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" q:about=\"\"/>\n";
    let authored = std::fs::read_to_string(&path).unwrap();
    let end = authored.rfind("</rdf:RDF>").unwrap();
    std::fs::write(
        &path,
        format!("{}{second}{}", &authored[..end], &authored[end..]),
    )
    .unwrap();
    let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
    doc.model.local_adjustments[1].adjustments.exposure = Some(-0.25);
    store.save(&doc).unwrap();
    let (_, reopened) = SidecarStore::open_sidecar(path).unwrap();
    assert_eq!(
        reopened.model.local_adjustments,
        doc.model.local_adjustments
    );
}

#[test]
fn a_mask_group_round_trips_with_its_shapes_and_how_they_combine() {
    use raw_core::types::{Mask, MaskCombine, MaskComponent, MaskGroup};
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("group.xmp");
    let shapes = layers();
    let mut group = MaskGroup::new(vec![
        MaskComponent::new(shapes[0].mask.clone(), MaskCombine::Add, false).unwrap(),
        MaskComponent::new(shapes[1].mask.clone(), MaskCombine::Subtract, true).unwrap(),
    ]);
    group.opacity = 0.5;
    group.invert = true;
    let grouped = LocalAdjustment {
        mask: Mask::Group(group),
        ..shapes[1].clone()
    };
    let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
    doc.model.local_adjustments = vec![shapes[0].clone(), grouped.clone()];
    store.save(&doc).unwrap();
    let (mut store, mut reopened) = SidecarStore::open_sidecar(path.clone()).unwrap();
    assert_eq!(
        reopened.model.local_adjustments,
        [shapes[0].clone(), grouped.clone()]
    );

    reopened.model.local_adjustments.remove(0);
    store.save(&reopened).unwrap();
    let (_, reopened) = SidecarStore::open_sidecar(path).unwrap();
    assert_eq!(reopened.model.local_adjustments, [grouped]);
}
