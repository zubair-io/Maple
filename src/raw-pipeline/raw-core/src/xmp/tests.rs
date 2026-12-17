//! Tests for the XMP sidecar parser. Split out of `mod.rs` to keep both
//! files under the 600-LOC hard cap (per CONTRIBUTING.md). No production
//! code needed to be touched: the parser's only public surface is
//! `parse()` plus the re-exported schema types, and both are reachable
//! from this sibling module via `super::*`.
//!
//! S5 effects, parametric tone-curve, and crop/straighten tests are further
//! split into the sibling `tests_effects.rs` (PR #1730 — this file crossed
//! the 600-LOC hard cap on its own).

#![cfg(test)]

use super::*;

/// Read a sidecar fixture under `test-fixtures/references/` (gitignored).
/// Panics when absent — callers are `#[cfg_attr(not(feature = "fixtures"),
/// ignore)]`, so the panic only fires when fixtures were explicitly
/// requested and the tree turned out to be incomplete (#1082).
fn load_fixture(rel: &str) -> String {
    let path = crate::test_support::fixtures::require_reference(rel);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read fixture {}: {}", path.display(), e))
}

#[test]
fn defaults() {
    let m = AdjustmentModel::default();
    assert_eq!(m.temperature, 6500.0);
    assert_eq!(m.tint, 0.0);
    assert_eq!(m.exposure, 0.0);
    assert_eq!(m.contrast, 0.0);
    assert_eq!(m.highlights, 0.0);
    assert_eq!(m.shadows, 0.0);
    assert_eq!(m.whites, 0.0);
    assert_eq!(m.blacks, 0.0);
    assert_eq!(m.dehaze, 0.0);
}

#[test]
#[cfg_attr(not(feature = "fixtures"), ignore)]
fn parse_baseline_is_reference_defaults() {
    let xml = load_fixture("test_0002/xmp/baseline.xmp");
    let m = parse(&xml).unwrap();
    // baseline.xmp is the camera's default reference-renderer sidecar,
    // which records the reference renderer's user-visible defaults
    // (Sharpness=40, SharpenRadius=1.0). As of #326,
    // `AdjustmentModel::default()` already encodes the reference-
    // renderer import baseline, so the explicit overrides below are
    // no-ops — we keep them spelled out to document what the test is
    // asserting and to fail loudly if a future commit shifts the
    // canonical defaults away from the reference renderer.
    let reference_defaults = AdjustmentModel {
        sharpen_amount: 40.0,
        sharpen_radius: 1.0,
        ..AdjustmentModel::default()
    };
    assert_eq!(m, reference_defaults);
}

#[test]
#[cfg_attr(not(feature = "fixtures"), ignore)]
fn parse_exposure_max() {
    let xml = load_fixture("test_0002/xmp/exposure_max.xmp");
    let m = parse(&xml).unwrap();
    assert!(m.exposure > 0.5, "exposure was {}", m.exposure);
    assert_eq!(m.dehaze, 0.0);
}

#[test]
#[cfg_attr(not(feature = "fixtures"), ignore)]
fn parse_dehaze_max() {
    let xml = load_fixture("test_0002/xmp/dehaze_max.xmp");
    let m = parse(&xml).unwrap();
    assert_eq!(m.dehaze, 100.0);
}

#[test]
#[cfg_attr(not(feature = "fixtures"), ignore)]
fn parse_wb_daylight_uses_preset() {
    let xml = load_fixture("test_0002/xmp/wb_daylight.xmp");
    let m = parse(&xml).unwrap();
    assert!(
        (m.temperature - 5500.0).abs() < 1.0,
        "expected 5500K from Daylight preset, got {}",
        m.temperature
    );
}

#[test]
#[cfg_attr(not(feature = "fixtures"), ignore)]
fn parse_wb_tungsten_uses_preset() {
    let xml = load_fixture("test_0002/xmp/wb_tungsten.xmp");
    let m = parse(&xml).unwrap();
    assert!(
        (m.temperature - 2850.0).abs() < 1.0,
        "expected 2850K from Tungsten preset, got {}",
        m.temperature
    );
}

#[test]
fn explicit_temperature_overrides_preset() {
    // If both WhiteBalance and Temperature are present, explicit wins.
    let xml = r#"<?xml version="1.0"?><x><rdf:Description xmlns:rdf="x" xmlns:crs="x"
        crs:WhiteBalance="Daylight" crs:Temperature="3200"/></x>"#;
    let m = parse(xml).unwrap();
    assert!((m.temperature - 3200.0).abs() < 1.0);
}

#[test]
fn unknown_wb_preset_leaves_defaults() {
    let xml = r#"<?xml version="1.0"?><x><rdf:Description xmlns:rdf="x" xmlns:crs="x"
        crs:WhiteBalance="As Shot"/></x>"#;
    let m = parse(xml).unwrap();
    assert_eq!(m.temperature, 6500.0);
    assert_eq!(m.tint, 0.0);
}

/// (#1729) — explicit `crs:Temperature` sets `temperature_seen`; absent does not.
#[test]
fn temperature_seen_set_when_explicit() {
    let xml = r#"<?xml version="1.0"?><x><rdf:Description xmlns:rdf="x" xmlns:crs="x"
        crs:WhiteBalance="Custom" crs:Temperature="5500" crs:Tint="20"/></x>"#;
    let m = parse(xml).unwrap();
    assert!(m.temperature_seen, "crs:Temperature present");
    assert!(m.tint_seen, "crs:Tint present");
}

/// (#1729) — tint-only Custom XMP: temperature_seen=false, tint_seen=true.
#[test]
fn tint_only_custom_wb_temperature_seen_false() {
    let xml = r#"<?xml version="1.0"?><x><rdf:Description xmlns:rdf="x" xmlns:crs="x"
        crs:WhiteBalance="Custom" crs:Tint="150"/></x>"#;
    let m = parse(xml).unwrap();
    assert!(!m.temperature_seen, "crs:Temperature absent");
    assert!(m.tint_seen, "crs:Tint present");
    // The model's temperature field still holds the default (6500); the
    // develop pipeline resolves it to as-shot at render time.
    assert_eq!(m.temperature, 6500.0);
    assert_eq!(m.tint, 150.0);
}

/// (#1729) — temperature-only Custom XMP: temperature_seen=true, tint_seen=false.
#[test]
fn temperature_only_custom_wb_tint_seen_false() {
    let xml = r#"<?xml version="1.0"?><x><rdf:Description xmlns:rdf="x" xmlns:crs="x"
        crs:WhiteBalance="Custom" crs:Temperature="4500"/></x>"#;
    let m = parse(xml).unwrap();
    assert!(m.temperature_seen, "crs:Temperature present");
    assert!(!m.tint_seen, "crs:Tint absent");
    assert_eq!(m.temperature, 4500.0);
    assert_eq!(m.tint, 0.0);
}

/// (#1729) — "As Shot" XMP: both seen-flags false (as-shot is resolved at
/// render time from the decode product, not from the XMP).
#[test]
fn as_shot_wb_both_seen_flags_false() {
    let xml = r#"<?xml version="1.0"?><x><rdf:Description xmlns:rdf="x" xmlns:crs="x"
        crs:WhiteBalance="As Shot"/></x>"#;
    let m = parse(xml).unwrap();
    assert!(!m.temperature_seen, "false for As Shot");
    assert!(!m.tint_seen, "false for As Shot");
}

/// (#1729) — default model: both seen-flags false.
#[test]
fn default_model_seen_flags_false() {
    let m = AdjustmentModel::default();
    assert!(!m.temperature_seen);
    assert!(!m.tint_seen);
}

#[test]
fn unknown_fields_are_ignored() {
    let xml = r#"<?xml version="1.0"?><x><rdf:Description xmlns:rdf="x" xmlns:crs="x"
        crs:Exposure2012="1.5" crs:SomeFutureField="99"/></x>"#;
    let m = parse(xml).unwrap();
    assert_eq!(m.exposure, 1.5);
}

#[test]
fn defaults_includes_new_slice2_fields() {
    let m = AdjustmentModel::default();
    assert_eq!(m.contrast, 0.0);
    assert_eq!(m.highlights, 0.0);
    assert_eq!(m.shadows, 0.0);
    assert_eq!(m.whites, 0.0);
    assert_eq!(m.blacks, 0.0);
}

#[test]
#[cfg_attr(not(feature = "fixtures"), ignore)]
fn parse_contrast_max() {
    let xml = load_fixture("test_0002/xmp/contrast_max.xmp");
    let m = parse(&xml).unwrap();
    assert_eq!(m.contrast, 100.0);
}

#[test]
#[cfg_attr(not(feature = "fixtures"), ignore)]
fn parse_highlights_min() {
    let xml = load_fixture("test_0002/xmp/highlights_min.xmp");
    let m = parse(&xml).unwrap();
    assert_eq!(m.highlights, -100.0);
}

#[test]
#[cfg_attr(not(feature = "fixtures"), ignore)]
fn parse_shadows_max() {
    let xml = load_fixture("test_0002/xmp/shadows_max.xmp");
    let m = parse(&xml).unwrap();
    assert_eq!(m.shadows, 100.0);
}

#[test]
#[cfg_attr(not(feature = "fixtures"), ignore)]
fn parse_whites_max() {
    let xml = load_fixture("test_0002/xmp/whites_max.xmp");
    let m = parse(&xml).unwrap();
    assert_eq!(m.whites, 100.0);
}

#[test]
#[cfg_attr(not(feature = "fixtures"), ignore)]
fn parse_blacks_min() {
    let xml = load_fixture("test_0002/xmp/blacks_min.xmp");
    let m = parse(&xml).unwrap();
    assert_eq!(m.blacks, -100.0);
}

#[test]
fn defaults_includes_slice3_presence_fields() {
    let m = AdjustmentModel::default();
    assert_eq!(m.vibrance, 0.0);
    assert_eq!(m.saturation, 0.0);
    assert_eq!(m.clarity, 0.0);
    assert_eq!(m.texture, 0.0);
}

#[test]
#[cfg_attr(not(feature = "fixtures"), ignore)]
fn parse_vibrance_max() {
    let xml = load_fixture("test_0002/xmp/vibrance_max.xmp");
    let m = parse(&xml).unwrap();
    assert_eq!(m.vibrance, 100.0);
}

#[test]
#[cfg_attr(not(feature = "fixtures"), ignore)]
fn parse_saturation_min() {
    let xml = load_fixture("test_0002/xmp/saturation_min.xmp");
    let m = parse(&xml).unwrap();
    assert_eq!(m.saturation, -100.0);
}

#[test]
#[cfg_attr(not(feature = "fixtures"), ignore)]
fn parse_clarity_max() {
    let xml = load_fixture("test_0002/xmp/clarity_max.xmp");
    let m = parse(&xml).unwrap();
    assert_eq!(m.clarity, 100.0);
}

#[test]
#[cfg_attr(not(feature = "fixtures"), ignore)]
fn parse_texture_min() {
    let xml = load_fixture("test_0002/xmp/texture_min.xmp");
    let m = parse(&xml).unwrap();
    assert_eq!(m.texture, -100.0);
}

/// Brightness (#1102): parses from the Maple-proprietary `papp:Brightness`
/// key. The legacy ACR PV2010 `crs:Brightness` key is deliberately NOT
/// mapped — different semantics (default +50, removed in PV2012); a
/// sidecar carrying it must leave the model at the default.
#[test]
fn parse_brightness() {
    let xml = r#"<?xml version="1.0"?>
        <x:xmpmeta xmlns:x="adobe:ns:meta/">
          <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
            <rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
              xmlns:papp="http://ns.justmaple.app/1.0/"
              papp:Brightness="-35"/>
          </rdf:RDF>
        </x:xmpmeta>"#;
    let m = parse(xml).unwrap();
    assert_eq!(m.brightness, -35.0);
}

/// PV2010 `crs:Brightness` must NOT be read into the Maple brightness
/// field (semantics mismatch — see `papp:Brightness` docs).
#[test]
fn crs_brightness_pv2010_is_ignored() {
    let xml = r#"<?xml version="1.0"?>
        <x:xmpmeta xmlns:x="adobe:ns:meta/">
          <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
            <rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
              crs:Brightness="50"/>
          </rdf:RDF>
        </x:xmpmeta>"#;
    let m = parse(xml).unwrap();
    assert_eq!(
        m.brightness, 0.0,
        "crs:Brightness (PV2010) must not map onto papp brightness"
    );
}

/// Absent `papp:Brightness` leaves the default (0 — stage no-op), and the
/// serializer omits the attribute at the default so a default model writes
/// no `papp:Brightness` at all. Non-default values round-trip through
/// serialize → parse.
#[test]
fn brightness_serialize_roundtrip_and_default_omission() {
    let mut m = AdjustmentModel::default();
    assert!(
        !serialize(&m).contains("papp:Brightness"),
        "default brightness must not be serialized"
    );

    m.brightness = 42.0;
    let frag = serialize(&m);
    assert!(
        frag.contains(r#"papp:Brightness="42""#),
        "got fragment: {}",
        frag
    );

    let xml = format!(
        r#"<?xml version="1.0"?>
        <x:xmpmeta xmlns:x="adobe:ns:meta/">
          <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
            <rdf:Description xmlns:papp="http://ns.justmaple.app/1.0/"{frag}/>
          </rdf:RDF>
        </x:xmpmeta>"#
    );
    let parsed = parse(&xml).unwrap();
    assert_eq!(parsed.brightness, 42.0);
}

#[test]
fn richness_uses_signed_slider_units_and_omits_wire_zero() {
    let fragment = |richness| {
        serialize(&AdjustmentModel {
            richness,
            ..AdjustmentModel::default()
        })
    };
    for amount in [0.0, 0.004, -0.004, f32::NAN, f32::INFINITY] {
        assert!(!fragment(amount).contains("papp:Richness"));
    }
    assert!(fragment(-56.789).contains(r#"papp:Richness="-56.79""#));
    assert!(fragment(100.0).contains(r#"papp:Richness="100""#));
}

/// Chroma pre-filter (#1104): parses from the Maple-proprietary
/// `papp:ChromaPrefilter` key. Deliberately distinct from ACR's
/// `crs:ColorNoiseReduction` (which maps onto the late-chain `nr_color`
/// NLM) — this stage runs inside the decode product.
#[test]
fn parse_chroma_prefilter() {
    let xml = r#"<?xml version="1.0"?>
        <x:xmpmeta xmlns:x="adobe:ns:meta/">
          <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
            <rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
              xmlns:papp="http://ns.justmaple.app/1.0/"
              papp:ChromaPrefilter="35"/>
          </rdf:RDF>
        </x:xmpmeta>"#;
    let m = parse(xml).unwrap();
    assert_eq!(m.chroma_prefilter, 35.0);
    // The decode-key field must not leak onto the NLM slider or vice versa.
    assert_eq!(m.nr_color, 25.0, "nr_color must stay at its default");
}

/// Absent `papp:ChromaPrefilter` leaves the default (0 — bit-identical
/// stage skip), the serializer omits the attribute at the default, and
/// non-default values round-trip through serialize → parse.
#[test]
fn chroma_prefilter_serialize_roundtrip_and_default_omission() {
    let mut m = AdjustmentModel::default();
    assert!(
        !serialize(&m).contains("papp:ChromaPrefilter"),
        "default chroma_prefilter must not be serialized"
    );

    m.chroma_prefilter = 35.0;
    let frag = serialize(&m);
    assert!(
        frag.contains(r#"papp:ChromaPrefilter="35""#),
        "got fragment: {}",
        frag
    );

    let xml = format!(
        r#"<?xml version="1.0"?>
        <x:xmpmeta xmlns:x="adobe:ns:meta/">
          <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
            <rdf:Description xmlns:papp="http://ns.justmaple.app/1.0/"{frag}/>
          </rdf:RDF>
        </x:xmpmeta>"#
    );
    let parsed = parse(&xml).unwrap();
    assert_eq!(parsed.chroma_prefilter, 35.0);
}

/// BM3D deep denoise (#1105): parses from the Maple-proprietary
/// `papp:DeepDenoise` key; absent → default 0 (bit-identical skip); the
/// serializer omits the attribute at the default; non-default values
/// round-trip serialize → parse.
#[test]
fn deep_denoise_parse_serialize_roundtrip_and_default_omission() {
    let xml = r#"<?xml version="1.0"?>
        <x:xmpmeta xmlns:x="adobe:ns:meta/">
          <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
            <rdf:Description xmlns:papp="http://ns.justmaple.app/1.0/"
              papp:DeepDenoise="70"/>
          </rdf:RDF>
        </x:xmpmeta>"#;
    let m = parse(xml).unwrap();
    assert_eq!(m.deep_denoise, 70.0);

    let mut m = AdjustmentModel::default();
    assert!(
        !serialize(&m).contains("papp:DeepDenoise"),
        "default deep_denoise must not be serialized"
    );
    m.deep_denoise = 70.0;
    let frag = serialize(&m);
    assert!(
        frag.contains(r#"papp:DeepDenoise="70""#),
        "got fragment: {}",
        frag
    );
    let xml = format!(
        r#"<?xml version="1.0"?><x><rdf:Description xmlns:rdf="x" xmlns:papp="x"{frag}/></x>"#
    );
    let parsed = parse(&xml).unwrap();
    assert_eq!(parsed.deep_denoise, 70.0);
}

// ---- White-balance provenance (#2434) --------------------------------------

fn wrap_papp(frag: &str) -> String {
    format!(
        r#"<?xml version="1.0"?>
        <x:xmpmeta xmlns:x="adobe:ns:meta/">
          <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
            <rdf:Description xmlns:papp="http://ns.justmaple.app/1.0/"{frag}/>
          </rdf:RDF>
        </x:xmpmeta>"#
    )
}

#[test]
fn wb_provenance_omitted_at_default_and_round_trips_a_sampled_pair() {
    let frag = serialize(&AdjustmentModel::default());
    for key in [
        "papp:WbSource",
        "papp:WbSampleX",
        "papp:WbSampleY",
        "papp:WbAlgorithmVersion",
    ] {
        assert!(
            !frag.contains(key),
            "{key} must not be serialized at the default: {frag}"
        );
    }

    let sampled = AdjustmentModel {
        wb_source: WbSource::Sampled,
        wb_sample_x: 0.25,
        wb_sample_y: 0.75,
        wb_algorithm_version: 1.0,
        ..AdjustmentModel::default()
    };
    let frag = serialize(&sampled);
    for key in [
        r#"papp:WbSource="Sampled""#,
        r#"papp:WbSampleX="0.25""#,
        r#"papp:WbSampleY="0.75""#,
        r#"papp:WbAlgorithmVersion="1""#,
    ] {
        assert!(frag.contains(key), "missing {key} in {frag}");
    }
    let parsed = parse(&wrap_papp(&frag)).unwrap();
    assert_eq!(parsed.wb_source, WbSource::Sampled);
    assert_eq!((parsed.wb_sample_x, parsed.wb_sample_y), (0.25, 0.75));
    assert_eq!(parsed.wb_algorithm_version, 1.0);
}

#[test]
fn wb_provenance_sample_point_travels_only_with_a_sampled_source() {
    // A Preset / Manual / Auto pair never carries coordinates, even if the
    // model still holds stale ones from an earlier sample.
    let preset = AdjustmentModel {
        wb_source: WbSource::Preset,
        wb_sample_x: 0.4,
        wb_sample_y: 0.6,
        ..AdjustmentModel::default()
    };
    let frag = serialize(&preset);
    assert!(frag.contains(r#"papp:WbSource="Preset""#), "{frag}");
    assert!(
        !frag.contains("papp:WbSampleX") && !frag.contains("papp:WbSampleY"),
        "{frag}"
    );
    let auto = AdjustmentModel {
        wb_source: WbSource::Auto,
        wb_algorithm_version: 1.0,
        ..AdjustmentModel::default()
    };
    let frag = serialize(&auto);
    assert!(
        frag.contains(r#"papp:WbSource="Auto" papp:WbAlgorithmVersion="1""#),
        "{frag}"
    );

    // A `Sampled` source with no version is a label a paste carried, not
    // provenance — `wb_source` is copyable, the point and the version are
    // not. Writing `0,0` there would claim a sample that never happened
    // (#3309).
    let pasted = AdjustmentModel {
        wb_source: WbSource::Sampled,
        wb_sample_x: 0.4,
        wb_sample_y: 0.6,
        ..AdjustmentModel::default()
    };
    let frag = serialize(&pasted);
    assert!(frag.contains(r#"papp:WbSource="Sampled""#), "{frag}");
    assert!(!frag.contains("papp:WbSampleX"), "{frag}");
    assert!(!frag.contains("papp:WbAlgorithmVersion"), "{frag}");

    // Nor does a version stranded on a source that cannot derive one.
    let manual = AdjustmentModel {
        wb_source: WbSource::Manual,
        wb_algorithm_version: 1.0,
        ..AdjustmentModel::default()
    };
    assert!(!serialize(&manual).contains("papp:WbAlgorithmVersion"));
}

#[test]
fn wb_source_parses_every_variant_and_survives_an_unknown_one() {
    for (wire, want) in [
        ("AsShot", WbSource::AsShot),
        ("Auto", WbSource::Auto),
        ("Preset", WbSource::Preset),
        ("Sampled", WbSource::Sampled),
        ("Manual", WbSource::Manual),
        ("manual", WbSource::Manual),
    ] {
        let m = parse(&wrap_papp(&format!(r#" papp:WbSource="{wire}""#))).unwrap();
        assert_eq!(m.wb_source, want, "{wire}");
    }
    // A source this build doesn't know is a caption it can't read, not a
    // reason to throw the sidecar away: the adjustments alongside it must
    // survive, and the label falls back to the default. Same rule as the
    // Swift and TS parsers (#3309).
    let m = parse(&wrap_papp(
        r#" papp:WbSource="Eyeballed" crs:Exposure2012="1.25""#,
    ))
    .expect("an unknown provenance label must not fail the parse");
    assert_eq!(m.wb_source, WbSource::AsShot);
    assert_eq!(
        m.exposure, 1.25,
        "the adjustments survive the unknown label"
    );
}
