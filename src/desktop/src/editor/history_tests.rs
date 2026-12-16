use std::fs;

use maple_sidecar::SidecarStore;

use super::*;

fn exposed(exposure: f32) -> SidecarDocument {
    let mut document = SidecarDocument::default();
    document.model.exposure = exposure;
    document
}

fn exposure(document: Option<SidecarDocument>) -> Option<f32> {
    document.map(|document| document.model.exposure)
}

const CURVED: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
   crs:Exposure2012="+0.50">
   <crs:ToneCurvePV2012>
    <rdf:Seq>
     <rdf:li>0, 0</rdf:li>
     <rdf:li>64, 40</rdf:li>
     <rdf:li>255, 255</rdf:li>
    </rdf:Seq>
   </crs:ToneCurvePV2012>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
"#;

const SATURATED: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
   crs:Saturation="+40">
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
"#;

#[test]
fn undo_and_redo_walk_the_committed_edits() {
    let mut history = History::new(&exposed(0.0));
    history.commit(&exposed(1.0));
    history.commit(&exposed(2.0));
    assert_eq!(exposure(history.undo(&exposed(2.0))), Some(1.0));
    assert_eq!(exposure(history.undo(&exposed(1.0))), Some(0.0));
    assert_eq!(exposure(history.undo(&exposed(0.0))), None);
    assert_eq!(exposure(history.redo(&exposed(0.0))), Some(1.0));
    assert!(history.can_redo(&exposed(1.0)));
    history.commit(&exposed(5.0));
    assert!(!history.can_redo(&exposed(5.0)), "a new edit drops redo");
    assert_eq!(exposure(history.undo(&exposed(5.0))), Some(1.0));
}

#[test]
fn undo_during_an_edit_first_ends_it() {
    let mut history = History::new(&exposed(0.0));
    assert!(history.can_undo(&exposed(0.5)));
    assert_eq!(exposure(history.undo(&exposed(0.5))), Some(0.0));
    assert_eq!(exposure(history.redo(&exposed(0.0))), Some(0.5));
}

#[test]
fn outside_changes_are_not_steps() {
    let mut history = History::new(&exposed(0.0));
    history.adopt(&exposed(3.0));
    assert!(!history.can_undo(&exposed(3.0)));
    history.commit(&exposed(3.0));
    assert!(history.undo(&exposed(3.0)).is_none());
}

#[test]
fn a_step_keeps_the_rating_given_since() {
    let mut history = History::new(&exposed(0.0));
    history.commit(&exposed(1.0));
    let mut rated = exposed(1.0);
    rated.culling.rating = 4;
    let undone = history.undo(&rated).unwrap();
    assert_eq!((undone.model.exposure, undone.culling.rating), (0.0, 4));
    let redone = history.redo(&undone).unwrap();
    assert_eq!((redone.model.exposure, redone.culling.rating), (1.0, 4));
}

#[test]
fn undoing_reset_all_brings_back_a_curve_the_panel_has_no_slider_for() {
    let folder = tempfile::tempdir().unwrap();
    let photo = folder.path().join("a.dng");
    let sidecar = folder.path().join("a.xmp");
    fs::write(&sidecar, CURVED).unwrap();
    let (mut store, mut document) = SidecarStore::open(&photo).unwrap();
    let mut history = History::new(&document);

    document.reset_develop().unwrap();
    history.commit(&document);
    store.save(&document).unwrap();
    assert!(!fs::read_to_string(&sidecar)
        .unwrap()
        .contains("ToneCurvePV2012"));

    let restored = history.undo(&document).unwrap();
    store.save(&restored).unwrap();
    let saved = fs::read_to_string(&sidecar).unwrap();
    assert!(saved.contains("ToneCurvePV2012"), "{saved}");
    assert!(saved.contains("64, 40"), "{saved}");
    assert!(saved.contains("Exposure2012=\"0.5\""), "{saved}");

    let reset = history.redo(&restored).unwrap();
    store.save(&reset).unwrap();
    assert!(!fs::read_to_string(&sidecar)
        .unwrap()
        .contains("ToneCurvePV2012"));
}

#[test]
fn undo_after_a_merged_outside_change_keeps_that_change() {
    let folder = tempfile::tempdir().unwrap();
    let photo = folder.path().join("a.dng");
    let sidecar = folder.path().join("a.xmp");
    let (mut store, opened) = SidecarStore::open(&photo).unwrap();
    let mut history = History::new(&opened);
    let mut edited = opened.clone();
    edited.model.exposure = 1.0;
    history.commit(&edited);

    fs::write(&sidecar, SATURATED).unwrap();
    let merged = store
        .save(&edited)
        .unwrap()
        .expect("an outside change to merge");
    history.rebase(&merged);
    history.adopt(&merged.document);
    assert_eq!(merged.document.model.exposure, 1.0);
    assert_eq!(merged.document.model.saturation, 40.0);

    let undone = history.undo(&merged.document).unwrap();
    assert_eq!(undone.model.exposure, 0.0);
    assert_eq!(
        undone.model.saturation, 40.0,
        "undo kept the outside change"
    );
    store.save(&undone).unwrap();
    let (_, reread) = SidecarStore::open(&photo).unwrap();
    assert_eq!(reread.model.exposure, 0.0);
    assert_eq!(reread.model.saturation, 40.0);
}
