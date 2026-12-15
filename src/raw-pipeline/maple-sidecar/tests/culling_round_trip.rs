use maple_sidecar::{Culling, Flag, SidecarDocument, SidecarStore};

const FOREIGN: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:lr="http://ns.adobe.com/lightroom/1.0/" xmp:Rating="2" lr:Private="kept"/></rdf:RDF></x:xmpmeta>"#;

#[test]
fn culling_changes_keep_foreign_xml_and_read_back() {
    let mut document = SidecarDocument::parse(FOREIGN).unwrap();
    assert_eq!(document.culling.rating, 2);
    document.culling = Culling {
        rating: 5,
        flag: Flag::Pick,
    };
    let written = document.serialize().unwrap();
    assert!(written.contains(r#"lr:Private="kept""#));
    let read = SidecarDocument::parse(&written).unwrap();
    assert_eq!(read.culling.rating, 5);
    assert_eq!(read.culling.flag, Flag::Pick);
}

#[test]
fn a_store_saves_beside_the_original_and_leaves_the_original_alone() {
    let folder = tempfile::tempdir().unwrap();
    let original = folder.path().join("a.dng");
    std::fs::write(&original, b"raw bytes").unwrap();
    let (mut store, mut document) = SidecarStore::open(&original).unwrap();
    document.culling.flag = Flag::Reject;
    store.save(&document).unwrap();
    assert_eq!(std::fs::read(&original).unwrap(), b"raw bytes");
    let (_, reopened) = SidecarStore::open(&original).unwrap();
    assert_eq!(reopened.culling.flag, Flag::Reject);
    assert_eq!(store.path(), folder.path().join("a.xmp"));
}
