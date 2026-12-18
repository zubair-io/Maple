use std::fs;

use maple_sidecar::{SidecarDocument, SidecarStore};
use raw_core::types::adjustment::{ToneCurve, ToneCurveMode};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../test-fixtures");

fn fixture(path: &str) -> String {
    fs::read_to_string(format!("{FIXTURES}/{path}")).unwrap()
}

fn bent() -> ToneCurve {
    ToneCurve::new(vec![(0.0, 0.0), (0.5, 0.55), (1.0, 1.0)])
}

#[test]
fn scene_and_display_curves_save_and_read_back() {
    let folder = tempfile::tempdir().unwrap();
    let photo = folder.path().join("a.dng");
    let (mut store, mut document) = SidecarStore::open(&photo).unwrap();
    document.model.tone_curve_luma = bent();
    document.model.tone_curve_blue = ToneCurve::new(vec![(0.0, 0.1), (1.0, 0.9)]);
    document.model.display_tone_curve_luma =
        ToneCurve::new(vec![(0.0, 0.0), (0.25, 0.2), (1.0, 1.0)]);
    document.model.display_tone_curve_red = bent();
    document.model.tone_curve_mode = ToneCurveMode::RatioPreserving;
    store.save(&document).unwrap();

    let written = fs::read_to_string(folder.path().join("a.xmp")).unwrap();
    assert!(written.contains(
        "      <papp:SceneLinearToneCurve>\n        <rdf:Seq>\n          <rdf:li>0, 0</rdf:li>\n          <rdf:li>127.5, 140.25</rdf:li>\n          <rdf:li>255, 255</rdf:li>\n        </rdf:Seq>\n      </papp:SceneLinearToneCurve>"
    ), "{written}");
    assert!(
        written.contains("papp:ToneCurveMode=\"RatioPreserving\""),
        "{written}"
    );
    let order = [
        "<papp:SceneLinearToneCurve>",
        "<papp:SceneLinearToneCurveBlue>",
        "<crs:ToneCurvePV2012>",
        "<crs:ToneCurvePV2012Red>",
    ]
    .map(|element| written.find(element).unwrap());
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{written}");

    let (_, read) = SidecarStore::open(&photo).unwrap();
    assert_eq!(read.model.tone_curve_luma, document.model.tone_curve_luma);
    assert_eq!(read.model.tone_curve_blue, document.model.tone_curve_blue);
    assert_eq!(
        read.model.display_tone_curve_luma,
        document.model.display_tone_curve_luma
    );
    assert_eq!(
        read.model.display_tone_curve_red,
        document.model.display_tone_curve_red
    );
    assert_eq!(read.model.tone_curve_mode, ToneCurveMode::RatioPreserving);
    assert_eq!(
        raw_core::xmp::parse(&written).unwrap().tone_curve_luma,
        bent()
    );
}

#[test]
fn clearing_a_curve_removes_its_element() {
    let folder = tempfile::tempdir().unwrap();
    let photo = folder.path().join("a.dng");
    let (mut store, mut document) = SidecarStore::open(&photo).unwrap();
    document.model.tone_curve_luma = bent();
    document.model.display_tone_curve_green = bent();
    store.save(&document).unwrap();
    let (mut store, mut reopened) = SidecarStore::open(&photo).unwrap();
    reopened.model.tone_curve_luma = ToneCurve::default();
    store.save(&reopened).unwrap();
    let written = fs::read_to_string(folder.path().join("a.xmp")).unwrap();
    assert!(!written.contains("SceneLinearToneCurve"), "{written}");
    assert!(written.contains("<crs:ToneCurvePV2012Green>"), "{written}");

    let (mut store, mut cleared) = SidecarStore::open(&photo).unwrap();
    cleared.model.display_tone_curve_green = ToneCurve::default();
    store.save(&cleared).unwrap();
    let empty = fs::read_to_string(folder.path().join("a.xmp")).unwrap();
    assert!(
        !empty.contains("ToneCurve") && !empty.contains("rdf:Seq"),
        "{empty}"
    );
    assert!(SidecarDocument::parse(&empty)
        .unwrap()
        .model
        .display_tone_curve_green
        .is_identity());
}

#[test]
fn a_lightroom_curve_survives_an_unrelated_edit_byte_for_byte() {
    let source = fixture("tone-exposure/test_0017/baseline.acr.xmp");
    let mut document = SidecarDocument::parse(&source).unwrap();
    assert!(!document.model.display_tone_curve_luma.is_identity());
    let curves = |xml: &str| {
        let start = xml.find("<crs:ToneCurvePV2012>").unwrap();
        let end = xml.find("</crs:ToneCurvePV2012Blue>").unwrap();
        xml[start..end].to_owned()
    };
    document.model.exposure = 0.7;
    let written = document.serialize().unwrap();
    assert_eq!(curves(&written), curves(&source));
    assert_eq!(written.matches("<crs:ToneCurvePV2012>").count(), 1);
    let read = SidecarDocument::parse(&written).unwrap();
    assert_eq!(
        read.model.display_tone_curve_luma,
        document.model.display_tone_curve_luma
    );
    assert_eq!(read.model.exposure, 0.7);
}

#[test]
fn editing_an_authored_curve_rewrites_it_where_it_stood() {
    let source = fixture("tone-exposure/test_0017/baseline.acr.xmp");
    let mut document = SidecarDocument::parse(&source).unwrap();
    document.model.display_tone_curve_red = bent();
    let written = document.serialize().unwrap();
    assert_eq!(written.matches("<crs:ToneCurvePV2012Red>").count(), 1);
    let red = written.find("<crs:ToneCurvePV2012Red>").unwrap();
    assert!(written.find("<crs:ToneCurvePV2012>").unwrap() < red);
    assert!(red < written.find("<crs:ToneCurvePV2012Green>").unwrap());
    let read = SidecarDocument::parse(&written).unwrap();
    assert_eq!(read.model.display_tone_curve_red, bent());
}

#[test]
fn an_unedited_document_saves_byte_identical() {
    for path in [
        "workflow/v1-sidecar.xmp",
        "tone-exposure/test_0017/baseline.acr.xmp",
    ] {
        let once = SidecarDocument::parse(&fixture(path))
            .unwrap()
            .serialize()
            .unwrap();
        let twice = SidecarDocument::parse(&once).unwrap().serialize().unwrap();
        assert_eq!(once, twice, "{path}");
    }
    let empty = SidecarDocument::default().serialize().unwrap();
    assert!(!empty.contains("ToneCurve"), "{empty}");
}

#[test]
fn a_redrawn_curve_writes_the_canonical_bytes() {
    let source = fixture("workflow/v1-sidecar.xmp");
    let document = SidecarDocument::parse(&source).unwrap();
    let kept = document.serialize().unwrap();
    let mut cleared = document.clone();
    cleared.model.tone_curve_luma = ToneCurve::default();
    let mut redrawn = SidecarDocument::parse(&cleared.serialize().unwrap()).unwrap();
    redrawn.model.tone_curve_luma = document.model.tone_curve_luma.clone();
    assert_eq!(redrawn.serialize().unwrap(), kept);
}

#[test]
fn clearing_the_first_curve_while_drawing_another_saves() {
    let folder = tempfile::tempdir().unwrap();
    let photo = folder.path().join("a.dng");
    let (mut store, mut document) = SidecarStore::open(&photo).unwrap();
    document.model.tone_curve_luma = bent();
    store.save(&document).unwrap();
    let (mut store, mut reopened) = SidecarStore::open(&photo).unwrap();
    reopened.model.tone_curve_luma = ToneCurve::default();
    reopened.model.tone_curve_red = bent();
    store.save(&reopened).unwrap();
    let written = fs::read_to_string(folder.path().join("a.xmp")).unwrap();
    assert!(
        !written.contains("<papp:SceneLinearToneCurve>"),
        "{written}"
    );
    let read = SidecarDocument::parse(&written).unwrap().model;
    assert!(read.tone_curve_luma.is_identity());
    assert_eq!(read.tone_curve_red, bent());
}

#[test]
fn a_curve_uses_the_documents_own_rdf_prefix() {
    let source = "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n  <r:RDF xmlns:r=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n    <r:Description r:about=\"\">\n      <dc:title xmlns:dc=\"http://purl.org/dc/elements/1.1/\">kept</dc:title>\n    </r:Description>\n  </r:RDF>\n</x:xmpmeta>\n";
    let mut document = SidecarDocument::parse(source).unwrap();
    document.model.tone_curve_luma = bent();
    let written = document.serialize().unwrap();
    assert!(
        written.contains("<r:Seq>") && !written.contains("rdf:"),
        "{written}"
    );
    assert!(written.contains(">kept</dc:title>"), "{written}");
    let read = SidecarDocument::parse(&written).unwrap();
    assert_eq!(read.model.tone_curve_luma, bent());
}

#[test]
fn a_curve_in_an_earlier_description_keeps_that_descriptions_prefixes() {
    let folder = tempfile::tempdir().unwrap();
    let photo = folder.path().join("a.dng");
    fs::write(
        folder.path().join("a.xmp"),
        concat!(
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n",
            " <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n",
            "  <r:Description r:about=\"\"\n",
            "    xmlns:r=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"\n",
            "    xmlns:acr=\"http://ns.adobe.com/camera-raw-settings/1.0/\">\n",
            "   <acr:ToneCurvePV2012>\n",
            "    <r:Seq>\n",
            "     <r:li>0, 0</r:li>\n",
            "     <r:li>255, 255</r:li>\n",
            "    </r:Seq>\n",
            "   </acr:ToneCurvePV2012>\n",
            "  </r:Description>\n",
            "  <rdf:Description rdf:about=\"\"\n",
            "    xmlns:crs=\"http://ns.adobe.com/camera-raw-settings/1.0/\"\n",
            "    crs:Exposure2012=\"0.25\"/>\n",
            " </rdf:RDF>\n",
            "</x:xmpmeta>\n",
        ),
    )
    .unwrap();
    let (mut store, mut document) = SidecarStore::open(&photo).unwrap();
    document.model.display_tone_curve_luma = bent();
    store.save(&document).unwrap();

    let written = fs::read_to_string(folder.path().join("a.xmp")).unwrap();
    assert!(
        written.contains("<acr:ToneCurvePV2012>\n     <r:Seq>\n       <r:li>0, 0</r:li>\n       <r:li>127.5, 140.25</r:li>"),
        "{written}"
    );
    assert!(written.contains("</acr:ToneCurvePV2012>"), "{written}");
    let (_, read) = SidecarStore::open(&photo).unwrap();
    assert_eq!(read.model.display_tone_curve_luma, bent());
}

#[test]
fn a_curve_that_declares_its_own_prefix_keeps_the_declaration() {
    let folder = tempfile::tempdir().unwrap();
    let photo = folder.path().join("a.dng");
    fs::write(
        folder.path().join("a.xmp"),
        concat!(
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n",
            " <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n",
            "  <rdf:Description rdf:about=\"\">\n",
            "   <acr:ToneCurvePV2012 xmlns:acr=\"http://ns.adobe.com/camera-raw-settings/1.0/\" x:note=\"a > b\">\n",
            "    <rdf:Seq>\n",
            "     <rdf:li>0, 0</rdf:li>\n",
            "     <rdf:li>255, 255</rdf:li>\n",
            "    </rdf:Seq>\n",
            "   </acr:ToneCurvePV2012>\n",
            "  </rdf:Description>\n",
            " </rdf:RDF>\n",
            "</x:xmpmeta>\n",
        ),
    )
    .unwrap();
    let (mut store, mut document) = SidecarStore::open(&photo).unwrap();
    document.model.display_tone_curve_luma = bent();
    store.save(&document).unwrap();

    let written = fs::read_to_string(folder.path().join("a.xmp")).unwrap();
    assert!(
        written.contains(
            "<acr:ToneCurvePV2012 xmlns:acr=\"http://ns.adobe.com/camera-raw-settings/1.0/\" x:note=\"a > b\">\n"
        ),
        "{written}"
    );
    let (_, read) = SidecarStore::open(&photo).unwrap();
    assert_eq!(read.model.display_tone_curve_luma, bent());
}
