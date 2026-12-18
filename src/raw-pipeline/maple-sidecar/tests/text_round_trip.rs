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

#[test]
fn the_iptc_texts_are_attributes_every_reader_finds() {
    let mut document = SidecarDocument::parse(LIGHTROOM).unwrap();
    document
        .set_text(TextField::Headline, "Boats \"at\" dusk")
        .unwrap();
    document.set_text(TextField::City, "Hamburg").unwrap();
    document.set_text(TextField::Sublocation, "Pier 7").unwrap();
    document
        .set_text(TextField::Instructions, "Line one\nLine two")
        .unwrap();
    document
        .set_text(TextField::UsageTerms, "Editorial only")
        .unwrap();
    let written = document.serialize().unwrap();
    assert!(written.contains(r#"photoshop:Headline="Boats &quot;at&quot; dusk""#));
    assert!(written.contains(r#"Iptc4xmpCore:Location="Pier 7""#));
    assert_eq!(
        written
            .matches("xmlns:photoshop=\"http://ns.adobe.com/photoshop/1.0/\"")
            .count(),
        1
    );
    assert!(
        written.find("<dc:subject>").unwrap() < written.find("<xmpRights:UsageTerms>").unwrap()
    );
    let reread = SidecarDocument::parse(&written).unwrap();
    assert_eq!(
        reread.text(TextField::Instructions).unwrap().as_deref(),
        Some("Line one\nLine two")
    );
    assert_eq!(
        reread.text(TextField::UsageTerms).unwrap().as_deref(),
        Some("Editorial only")
    );
    assert_eq!(
        reread.text(TextField::City).unwrap().as_deref(),
        Some("Hamburg")
    );
    assert_eq!(
        reread.text(TextField::Title).unwrap().as_deref(),
        Some("Harbour")
    );
    assert_eq!(reread.culling.rating, 3);
}

#[test]
fn an_iptc_text_written_as_an_element_is_read_and_replaced() {
    let source = LIGHTROOM.replace(
        "<dc:subject>",
        "<ps:Credit xmlns:ps=\"http://ns.adobe.com/photoshop/1.0/\">Agency</ps:Credit>\n      <dc:subject>",
    );
    let mut document = SidecarDocument::parse(&source).unwrap();
    assert_eq!(
        document.text(TextField::Credit).unwrap().as_deref(),
        Some("Agency")
    );
    document.set_text(TextField::Credit, "Wire").unwrap();
    let written = document.serialize().unwrap();
    assert!(!written.contains("Agency"));
    assert_eq!(
        SidecarDocument::parse(&written)
            .unwrap()
            .text(TextField::Credit)
            .unwrap()
            .as_deref(),
        Some("Wire")
    );
    document.set_text(TextField::Credit, " ").unwrap();
    let cleared = document.serialize().unwrap();
    assert!(!cleared.contains("Credit"));
    assert!(cleared.contains("<dc:subject>"));
}

#[test]
fn a_bare_description_takes_the_iptc_texts() {
    let mut document = SidecarDocument::parse(BARE).unwrap();
    document.set_text(TextField::Country, "Germany").unwrap();
    document.set_text(TextField::State, "Hamburg").unwrap();
    let reread = SidecarDocument::parse(&document.serialize().unwrap()).unwrap();
    assert_eq!(
        reread.text(TextField::Country).unwrap().as_deref(),
        Some("Germany")
    );
    assert_eq!(
        reread.text(TextField::State).unwrap().as_deref(),
        Some("Hamburg")
    );
    assert_eq!(reread.culling.rating, 2);
}

#[test]
fn the_copyright_status_and_country_code_share_one_namespace_declaration_each() {
    let mut document = SidecarDocument::parse(LIGHTROOM).unwrap();
    document
        .set_text(TextField::UsageTerms, "Editorial only")
        .unwrap();
    document
        .set_text(TextField::CopyrightStatus, "True")
        .unwrap();
    document.set_text(TextField::Sublocation, "Pier 7").unwrap();
    document.set_text(TextField::CountryCode, "DE").unwrap();
    let written = document.serialize().unwrap();
    assert!(written.contains(r#"xmpRights:Marked="True""#));
    assert!(written.contains(r#"Iptc4xmpCore:CountryCode="DE""#));
    assert_eq!(written.matches("xmlns:xmpRights=").count(), 1);
    assert_eq!(written.matches("xmlns:Iptc4xmpCore=").count(), 1);
    let mut reread = SidecarDocument::parse(&written).unwrap();
    assert_eq!(
        reread.text(TextField::CopyrightStatus).unwrap().as_deref(),
        Some("True")
    );
    reread.set_text(TextField::CopyrightStatus, "").unwrap();
    let cleared = reread.serialize().unwrap();
    assert!(!cleared.contains("xmpRights:Marked"));
    assert_eq!(
        SidecarDocument::parse(&cleared)
            .unwrap()
            .text(TextField::UsageTerms)
            .unwrap()
            .as_deref(),
        Some("Editorial only")
    );
}

#[test]
fn the_capture_time_and_position_are_kept_as_every_writer_spells_them() {
    let mut document = SidecarDocument::parse(BARE).unwrap();
    document
        .set_text(TextField::CaptureTime, "2026-12-18T09:30:00")
        .unwrap();
    document
        .set_text(TextField::TimeZone, "Europe/Paris")
        .unwrap();
    document.set_text(TextField::Latitude, "48.8566").unwrap();
    document
        .set_text(TextField::Longitude, "-122.4194")
        .unwrap();
    document.set_text(TextField::Altitude, "-12.5").unwrap();
    let written = document.serialize().unwrap();
    for attribute in [
        r#"exif:DateTimeOriginal="2026-12-18T09:30:00""#,
        r#"papp:TimeZone="Europe/Paris""#,
        r#"exif:GPSLatitude="48,51.3960N""#,
        r#"exif:GPSLongitude="122,25.1640W""#,
        r#"exif:GPSAltitude="12500/1000""#,
        r#"exif:GPSAltitudeRef="1""#,
        r#"xmlns:exif="http://ns.adobe.com/exif/1.0/""#,
        r#"xmp:Rating="2""#,
    ] {
        assert!(written.contains(attribute), "{attribute} in {written}");
    }

    let mut reread = SidecarDocument::parse(&written).unwrap();
    let text = |document: &SidecarDocument, field| document.text(field).unwrap();
    assert_eq!(
        text(&reread, TextField::Latitude).as_deref(),
        Some("48.8566")
    );
    assert_eq!(
        text(&reread, TextField::Longitude).as_deref(),
        Some("-122.4194")
    );
    assert_eq!(text(&reread, TextField::Altitude).as_deref(), Some("-12.5"));

    assert!(reread.set_text(TextField::Latitude, "north").is_err());
    assert!(reread.set_text(TextField::Latitude, "90.5").is_err());
    assert_eq!(
        text(&reread, TextField::Latitude).as_deref(),
        Some("48.8566")
    );

    reread.set_text(TextField::Altitude, "").unwrap();
    reread.set_text(TextField::Latitude, " ").unwrap();
    let cleared = reread.serialize().unwrap();
    assert!(!cleared.contains("GPSAltitude"), "{cleared}");
    assert!(!cleared.contains("GPSLatitude"), "{cleared}");
    assert!(cleared.contains("exif:GPSLongitude"), "{cleared}");
}
