use maple_sidecar::SidecarStore;
use raw_core::types::{Point2, RetouchKind, RetouchSpot};

fn spots() -> Vec<RetouchSpot> {
    let at = |x, y| Point2 { x, y };
    vec![
        RetouchSpot::new(RetouchKind::Heal, at(0.25, 0.5), at(0.375, 0.5), 0.03125),
        RetouchSpot::new(RetouchKind::Clone, at(0.75, 0.25), at(0.5, 0.25), 0.0625),
    ]
}

const LIGHTROOM_BRUSHED: &str = r#"<rdf:li>
     <rdf:Description crs:SpotType="heal" crs:SourceState="sourceAutoComputed" crs:Method="gaussian" crs:SourceX="0.4" crs:SourceY="0.4" crs:Opacity="1" crs:Feather="0" crs:Seed="-1">
      <crs:Masks>
       <rdf:Seq>
        <rdf:li crs:What="Mask/Paint" crs:MaskValue="1" crs:Radius="0.01" crs:Flow="1" crs:Dabs="d 0.5 0.5"/>
       </rdf:Seq>
      </crs:Masks>
     </rdf:Description>
    </rdf:li>"#;

#[test]
fn spots_round_trip_in_order_with_the_upright_stamp_and_clear_away() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("spots.xmp");
    let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
    doc.model.retouch_spots = spots();
    store.save(&doc).unwrap();
    let xml = std::fs::read_to_string(&path).unwrap();
    assert!(
        xml.contains(r#"papp:RetouchFrameVersion="2""#),
        "got: {xml}"
    );
    let (mut store, mut reopened) = SidecarStore::open_sidecar(path.clone()).unwrap();
    assert_eq!(reopened.model.retouch_spots, spots());

    reopened.model.retouch_spots.clear();
    store.save(&reopened).unwrap();
    let xml = std::fs::read_to_string(&path).unwrap();
    assert!(!xml.contains("RetouchAreas") && !xml.contains("RetouchFrameVersion"));
}

#[test]
fn a_brushed_lightroom_repair_survives_every_spot_edit() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("lightroom.xmp");
    std::fs::write(
        &path,
        format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:Version="15.0">
   <crs:RetouchAreas>
    <rdf:Seq>
    {LIGHTROOM_BRUSHED}
    </rdf:Seq>
   </crs:RetouchAreas>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
"#
        ),
    )
    .unwrap();
    let kept = |step: &str| {
        let xml = std::fs::read_to_string(&path).unwrap();
        assert!(xml.contains(LIGHTROOM_BRUSHED), "{step}: {xml}");
        assert_eq!(xml.matches("<crs:RetouchAreas>").count(), 1, "{step}");
    };
    let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
    assert!(doc.model.retouch_spots.is_empty());
    doc.model.retouch_spots = spots();
    store.save(&doc).unwrap();
    kept("added");
    let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
    assert_eq!(doc.model.retouch_spots, spots());
    doc.model.retouch_spots.clear();
    store.save(&doc).unwrap();
    kept("cleared");
}
