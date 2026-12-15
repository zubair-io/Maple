use maple_sidecar::{ColorLabel, Culling, Flag, SidecarDocument, SidecarStore};

const FOREIGN: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:lr="http://ns.adobe.com/lightroom/1.0/" xmp:Rating="2" lr:Private="kept"/></rdf:RDF></x:xmpmeta>"#;

#[test]
fn culling_changes_keep_foreign_xml_and_read_back() {
    let mut document = SidecarDocument::parse(FOREIGN).unwrap();
    assert_eq!(document.culling.rating, 2);
    document.culling = Culling {
        rating: 5,
        flag: Flag::Pick,
        label: Some(ColorLabel::Green),
    };
    let written = document.serialize().unwrap();
    assert!(written.contains(r#"lr:Private="kept""#));
    let read = SidecarDocument::parse(&written).unwrap();
    assert_eq!(read.culling.rating, 5);
    assert_eq!(read.culling.flag, Flag::Pick);
    assert_eq!(read.culling.label, Some(ColorLabel::Green));
}

fn labelled(adobe: &str) -> String {
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmp:Label="{adobe}"/></rdf:RDF></x:xmpmeta>"#
    )
}

fn relabel(source: &str, label: Option<ColorLabel>) -> (String, Option<ColorLabel>) {
    let mut document = SidecarDocument::parse(source).unwrap();
    document.culling.label = label;
    let written = document.serialize().unwrap();
    let read = SidecarDocument::parse(&written).unwrap().culling.label;
    (written, read)
}

#[test]
fn adobe_colour_words_read_as_labels_and_stay_until_contradicted() {
    let red = labelled("Red");
    assert_eq!(
        SidecarDocument::parse(&red).unwrap().culling.label,
        Some(ColorLabel::Red)
    );
    let (untouched, label) = relabel(&red, Some(ColorLabel::Red));
    assert!(untouched.contains(r#"xmp:Label="Red""#));
    assert_eq!(label, Some(ColorLabel::Red));
    let (changed, label) = relabel(&red, Some(ColorLabel::Blue));
    assert!(!changed.contains("xmp:Label"));
    assert_eq!(label, Some(ColorLabel::Blue));
    let (cleared, label) = relabel(&red, None);
    assert!(!cleared.contains("xmp:Label"));
    assert_eq!(label, None);
}

#[test]
fn a_custom_adobe_label_is_never_touched() {
    let to_do = labelled("To Do");
    let (written, label) = relabel(&to_do, Some(ColorLabel::Yellow));
    assert!(written.contains(r#"xmp:Label="To Do""#));
    assert!(written.contains(r#"papp:ColorLabel="yellow""#));
    assert_eq!(label, Some(ColorLabel::Yellow));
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

#[test]
fn a_legacy_maple_namespace_label_keeps_an_unchanged_adobe_word() {
    let source = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:papp="http://ns.justmaple.app/1.0/" xmp:Label="Red" papp:ColorLabel="blue"/></rdf:RDF></x:xmpmeta>"#;
    let mut document = SidecarDocument::parse(source).unwrap();
    assert_eq!(document.culling.label, Some(ColorLabel::Blue));
    document.culling.rating = 3;
    let written = document.serialize().unwrap();
    assert!(written.contains(r#"xmp:Label="Red""#), "{written}");
    assert_eq!(
        SidecarDocument::parse(&written).unwrap().culling.label,
        Some(ColorLabel::Blue)
    );
}

#[test]
fn a_custom_label_in_another_description_survives_a_contradicted_colour() {
    let source = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmp:Label="To Do"/><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmp:Label="Red"/></rdf:RDF></x:xmpmeta>"#;
    let (written, label) = relabel(source, Some(ColorLabel::Blue));
    assert!(written.contains(r#"xmp:Label="To Do""#), "{written}");
    assert!(!written.contains(r#"xmp:Label="Red""#), "{written}");
    assert_eq!(label, Some(ColorLabel::Blue));
}
