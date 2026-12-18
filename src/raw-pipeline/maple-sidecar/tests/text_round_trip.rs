use maple_sidecar::{SidecarDocument, TextField};

const LIGHTROOM: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description rdf:about=""
      xmlns:dc="http://purl.org/dc/elements/1.1/"
      xmlns:xmp="http://ns.adobe.com/xap/1.0/"
      xmp:Rating="3">
      <dc:title>
        <rdf:Alt>
          <rdf:li xml:lang="de">Hafen</rdf:li>
          <rdf:li xml:lang="x-default">Harbour</rdf:li>
        </rdf:Alt>
      </dc:title>
      <dc:subject>
        <rdf:Bag>
          <rdf:li>boats</rdf:li>
        </rdf:Bag>
      </dc:subject>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>
"#;

const BARE: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmp:Rating="2"/></rdf:RDF></x:xmpmeta>"#;

#[test]
fn the_default_language_text_is_the_one_read() {
    let document = SidecarDocument::parse(LIGHTROOM).unwrap();
    assert_eq!(
        document.text(TextField::Title).unwrap().as_deref(),
        Some("Harbour")
    );
    assert_eq!(document.text(TextField::Caption).unwrap(), None);
}

#[test]
fn each_text_lands_in_the_slot_every_writer_gives_it() {
    let mut document = SidecarDocument::parse(LIGHTROOM).unwrap();
    document.set_text(TextField::Copyright, "© A & B").unwrap();
    document
        .set_text(TextField::Caption, " Boats at dusk ")
        .unwrap();
    document
        .set_text(TextField::Creator, "A. Photographer")
        .unwrap();
    let written = document.serialize().unwrap();
    let at = |needle: &str| written.find(needle).unwrap_or_else(|| panic!("{needle}"));
    assert!(at("<dc:title>") < at("<dc:creator>"));
    assert!(at("<dc:creator>") < at("<dc:description>"));
    assert!(at("<dc:description>") < at("<dc:subject>"));
    assert!(at("<dc:subject>") < at("<dc:rights>"));
    assert!(written.contains("<rdf:Seq>\n          <rdf:li>A. Photographer</rdf:li>"));
    assert!(written.contains(r#"<rdf:li xml:lang="x-default">© A &amp; B</rdf:li>"#));
    assert!(written.contains(r#"<rdf:li xml:lang="de">Hafen</rdf:li>"#));
    let again = SidecarDocument::parse(&written).unwrap();
    let read = |field| again.text(field).unwrap();
    assert_eq!(read(TextField::Caption).as_deref(), Some("Boats at dusk"));
    assert_eq!(read(TextField::Copyright).as_deref(), Some("© A & B"));
    assert_eq!(read(TextField::Creator).as_deref(), Some("A. Photographer"));
    assert_eq!(again.keywords().unwrap(), vec!["boats".to_owned()]);
}

#[test]
fn blank_text_removes_the_element_and_nothing_else() {
    let mut document = SidecarDocument::parse(LIGHTROOM).unwrap();
    document.set_text(TextField::Title, "  ").unwrap();
    let written = document.serialize().unwrap();
    assert!(!written.contains("dc:title"));
    assert!(written.contains("<rdf:li>boats</rdf:li>"));
    assert!(written.contains(r#"xmp:Rating="3""#));
}

#[test]
fn a_document_with_no_dublin_core_gains_the_namespace() {
    let mut document = SidecarDocument::parse(BARE).unwrap();
    document.set_text(TextField::Title, "First").unwrap();
    let written = document.serialize().unwrap();
    assert!(written.contains(r#"xmlns:dc="http://purl.org/dc/elements/1.1/""#));
    let again = SidecarDocument::parse(&written).unwrap();
    assert_eq!(
        again.text(TextField::Title).unwrap().as_deref(),
        Some("First")
    );
}

const DEFAULT_RDF: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <RDF xmlns="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <Description xmlns:r="http://www.w3.org/1999/02/22-rdf-syntax-ns#" r:about=""
      xmlns:xmp="http://ns.adobe.com/xap/1.0/"
      xmp:Rating="2">
    </Description>
  </RDF>
</x:xmpmeta>
"#;

const UNPREFIXED_RDF: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <RDF xmlns="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <Description xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmp:Rating="2">
    </Description>
  </RDF>
</x:xmpmeta>
"#;

#[test]
fn a_document_with_rdf_as_its_default_namespace_takes_text_and_keywords() {
    for source in [DEFAULT_RDF, UNPREFIXED_RDF] {
        let mut document = SidecarDocument::parse(source).unwrap();
        document.set_text(TextField::Title, "First").unwrap();
        document.set_keywords(&["sea".to_owned()]).unwrap();
        document.set_text(TextField::Title, "Second").unwrap();
        let written = document.serialize().unwrap();
        let again = SidecarDocument::parse(&written).unwrap();
        assert_eq!(
            again.text(TextField::Title).unwrap().as_deref(),
            Some("Second")
        );
        assert_eq!(again.keywords().unwrap(), vec!["sea".to_owned()]);
    }
}
