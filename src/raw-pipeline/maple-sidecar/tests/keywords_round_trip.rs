use maple_sidecar::{SidecarDocument, SidecarStore};

const LIGHTROOM: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description rdf:about=""
      xmlns:dc="http://purl.org/dc/elements/1.1/"
      xmlns:xmp="http://ns.adobe.com/xap/1.0/"
      xmlns:lr="http://ns.adobe.com/lightroom/1.0/"
      xmp:Rating="3">
      <dc:title>
        <rdf:Alt>
          <rdf:li xml:lang="x-default">Harbour</rdf:li>
        </rdf:Alt>
      </dc:title>
      <dc:subject>
        <rdf:Bag>
          <rdf:li>boats</rdf:li>
          <rdf:li> </rdf:li>
          <rdf:li>dusk</rdf:li>
          <rdf:li>boats</rdf:li>
        </rdf:Bag>
      </dc:subject>
      <lr:hierarchicalSubject>
        <rdf:Bag>
          <rdf:li>places|harbour</rdf:li>
        </rdf:Bag>
      </lr:hierarchicalSubject>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>
"#;

const BARE: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmp:Rating="2"/></rdf:RDF></x:xmpmeta>"#;

fn words(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

#[test]
fn keywords_read_without_blanks_or_repeats() {
    let document = SidecarDocument::parse(LIGHTROOM).unwrap();
    assert_eq!(document.keywords().unwrap(), words(&["boats", "dusk"]));
    assert!(SidecarDocument::parse(BARE)
        .unwrap()
        .keywords()
        .unwrap()
        .is_empty());
}

#[test]
fn a_changed_list_is_rewritten_where_it_stood_and_the_rest_is_kept() {
    let mut document = SidecarDocument::parse(LIGHTROOM).unwrap();
    document
        .set_keywords(&words(&["dusk", "R&D <1>", "dusk", ""]))
        .unwrap();
    let written = document.serialize().unwrap();
    assert!(written.contains("<rdf:li>R&amp;D &lt;1&gt;</rdf:li>"));
    assert!(written.contains("<rdf:li>places|harbour</rdf:li>"));
    assert!(written.contains(r#"<rdf:li xml:lang="x-default">Harbour</rdf:li>"#));
    assert!(!written.contains("boats"));
    let title = written.find("<dc:title>").unwrap();
    let subject = written.find("<dc:subject>").unwrap();
    let hierarchy = written.find("<lr:hierarchicalSubject>").unwrap();
    assert!(title < subject && subject < hierarchy);
    let read = SidecarDocument::parse(&written).unwrap();
    assert_eq!(read.keywords().unwrap(), words(&["dusk", "R&D <1>"]));
    assert_eq!(read.culling.rating, 3);
}

#[test]
fn a_first_keyword_opens_a_description_that_had_no_children() {
    let mut document = SidecarDocument::parse(BARE).unwrap();
    document.set_keywords(&words(&["family"])).unwrap();
    let written = document.serialize().unwrap();
    assert!(written.contains(r#"xmlns:dc="http://purl.org/dc/elements/1.1/""#));
    assert!(written.contains("</rdf:Description>"));
    let read = SidecarDocument::parse(&written).unwrap();
    assert_eq!(read.keywords().unwrap(), words(&["family"]));
    assert_eq!(read.culling.rating, 2);
}

#[test]
fn a_new_list_goes_after_the_title() {
    let untagged = LIGHTROOM.replace(
        &LIGHTROOM[LIGHTROOM.find("      <dc:subject>").unwrap()
            ..LIGHTROOM.find("      <lr:hierarchicalSubject>").unwrap()],
        "",
    );
    let mut document = SidecarDocument::parse(&untagged).unwrap();
    assert!(document.keywords().unwrap().is_empty());
    document.set_keywords(&words(&["boats"])).unwrap();
    let written = document.serialize().unwrap();
    let title = written.find("</dc:title>").unwrap();
    let subject = written.find("<dc:subject>").unwrap();
    let hierarchy = written.find("<lr:hierarchicalSubject>").unwrap();
    assert!(title < subject && subject < hierarchy);
    assert_eq!(written.matches("xmlns:dc=").count(), 1);
}

#[test]
fn clearing_removes_the_list_and_nothing_else() {
    let mut document = SidecarDocument::parse(LIGHTROOM).unwrap();
    document.set_keywords(&[]).unwrap();
    let written = document.serialize().unwrap();
    assert!(!written.contains("dc:subject"));
    assert!(written.contains("<lr:hierarchicalSubject>"));
    assert!(written.contains("<dc:title>"));
    assert!(SidecarDocument::parse(&written)
        .unwrap()
        .keywords()
        .unwrap()
        .is_empty());
}

#[test]
fn keywords_survive_a_develop_edit_and_a_save_to_disk() {
    let folder = tempfile::tempdir().unwrap();
    let photo = folder.path().join("IMG_0001.dng");
    std::fs::write(&photo, b"raw").unwrap();
    std::fs::write(folder.path().join("IMG_0001.xmp"), LIGHTROOM).unwrap();
    let (mut store, mut document) = SidecarStore::open(&photo).unwrap();
    document.set_keywords(&words(&["boats", "night"])).unwrap();
    document.model.exposure = 0.5;
    store.save(&document).unwrap();
    let (_, read) = SidecarStore::open(&photo).unwrap();
    assert_eq!(read.keywords().unwrap(), words(&["boats", "night"]));
    assert_eq!(read.model.exposure, 0.5);
}

#[test]
fn another_prefix_for_the_same_namespace_is_kept() {
    let aliased = LIGHTROOM
        .replace("xmlns:dc=", "xmlns:dublin=")
        .replace("dc:", "dublin:");
    let mut document = SidecarDocument::parse(&aliased).unwrap();
    assert_eq!(document.keywords().unwrap(), words(&["boats", "dusk"]));
    document.set_keywords(&words(&["one"])).unwrap();
    let written = document.serialize().unwrap();
    assert!(written.contains("<dublin:subject>") && !written.contains("<dc:subject>"));
    assert_eq!(
        SidecarDocument::parse(&written)
            .unwrap()
            .keywords()
            .unwrap(),
        words(&["one"])
    );
}

const TWO_RESOURCES: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:dc="http://purl.org/dc/elements/1.1/">
    <rdf:Description rdf:about="">
      <dc:subject>
        <rdf:Bag>
          <rdf:li>boats</rdf:li>
        </rdf:Bag>
      </dc:subject>
    </rdf:Description>
    <rdf:Description rdf:about="uuid:other">
      <dc:subject>
        <rdf:Bag>
          <rdf:li>theirs</rdf:li>
        </rdf:Bag>
      </dc:subject>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>
"#;

#[test]
fn another_resources_keywords_are_neither_read_nor_rewritten() {
    let mut document = SidecarDocument::parse(TWO_RESOURCES).unwrap();
    assert_eq!(document.keywords().unwrap(), words(&["boats"]));
    document.set_keywords(&words(&["dusk"])).unwrap();
    assert_eq!(document.keywords().unwrap(), words(&["dusk"]));
    let xml = document.serialize().unwrap();
    assert!(xml.contains("<rdf:li>theirs</rdf:li>"));
    document.set_keywords(&[]).unwrap();
    let cleared = document.serialize().unwrap();
    assert!(cleared.contains("<rdf:li>theirs</rdf:li>"));
    assert!(!cleared.contains("<rdf:li>dusk</rdf:li>"));
}

const LOCAL_DECLARATION: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="">
  <dc:subject xmlns:dc="http://purl.org/dc/elements/1.1/"><rdf:Bag><rdf:li>boats</rdf:li></rdf:Bag></dc:subject>
  <dc:subject xmlns:dc="http://purl.org/dc/elements/1.1/"/>
</rdf:Description></rdf:RDF></x:xmpmeta>"#;

#[test]
fn a_namespace_declared_on_the_keyword_element_stays_bound() {
    let mut document = SidecarDocument::parse(LOCAL_DECLARATION).unwrap();
    document.set_keywords(&words(&["dusk", "sea"])).unwrap();
    let xml = document.serialize().unwrap();
    assert!(xml.contains(r#"<dc:subject xmlns:dc="http://purl.org/dc/elements/1.1/">"#));
    let reread = SidecarDocument::parse(&xml).unwrap();
    assert_eq!(reread.keywords().unwrap(), words(&["dusk", "sea"]));
}
