use maple_sidecar::SidecarStore;
use raw_core::types::adjustment::DemosaicChoice;

#[test]
fn a_pinned_kernel_round_trips_and_auto_is_absent() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("kernel.xmp");
    for (choice, word) in [
        (DemosaicChoice::Amaze, Some("Amaze")),
        (DemosaicChoice::Rcd, Some("Rcd")),
        (DemosaicChoice::DualAmaze, Some("DualAmaze")),
        (DemosaicChoice::DualRcd, Some("DualRcd")),
        (DemosaicChoice::Lmmse, Some("Lmmse")),
        (DemosaicChoice::Auto, None),
    ] {
        let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
        doc.model.demosaic = choice;
        store.save(&doc).unwrap();
        let xml = std::fs::read_to_string(&path).unwrap();
        match word {
            Some(word) => assert!(xml.contains(&format!(r#"papp:Demosaic="{word}""#))),
            None => assert!(!xml.contains("papp:Demosaic")),
        }
        let (_, reopened) = SidecarStore::open_sidecar(path.clone()).unwrap();
        assert_eq!(reopened.model.demosaic, choice);
    }
}
