//! The point curves, the one part of a develop edit that is child elements rather than
//! attributes: the scene-linear `papp:SceneLinearToneCurve*`, Lightroom's
//! `crs:ToneCurvePV2012*` and the Oklab `papp:ColorCurve*` families, in the shape
//! raw-core's own serializer writes. A curve the edit left alone keeps its authored
//! bytes and place; a changed curve is rewritten where it stood; a new one goes first
//! in the last description, as the Windows writer places it; a cleared one is removed.
use std::ops::Range;

use raw_core::{
    types::adjustment::{AdjustmentModel, ToneCurve, TRANSFER_XMP_ELEMENTS},
    xmp::serialize_tone_curves,
};
use roxmltree::Node;

use super::{key, RDF};

fn curve<'a>(model: &'a AdjustmentModel, field: &str) -> Option<&'a ToneCurve> {
    Some(match field {
        "tone_curve_luma" => &model.tone_curve_luma,
        "tone_curve_red" => &model.tone_curve_red,
        "tone_curve_green" => &model.tone_curve_green,
        "tone_curve_blue" => &model.tone_curve_blue,
        "display_tone_curve_luma" => &model.display_tone_curve_luma,
        "display_tone_curve_red" => &model.display_tone_curve_red,
        "display_tone_curve_green" => &model.display_tone_curve_green,
        "display_tone_curve_blue" => &model.display_tone_curve_blue,
        "color_curve_hue_vs_hue" => &model.color_curve_hue_vs_hue,
        "color_curve_hue_vs_sat" => &model.color_curve_hue_vs_sat,
        "color_curve_hue_vs_luma" => &model.color_curve_hue_vs_luma,
        "color_curve_luma_vs_sat" => &model.color_curve_luma_vs_sat,
        "color_curve_sat_vs_sat" => &model.color_curve_sat_vs_sat,
        "color_curve_sat_vs_luma" => &model.color_curve_sat_vs_luma,
        _ => return None,
    })
}

/// One curve's element at `indent`, through raw-core's serializer so the bytes match
/// every other writer's, with its list in the document's own RDF prefix; nothing for
/// the identity.
fn block(field: &str, points: &ToneCurve, indent: &str, rdf: &str) -> String {
    let mut only = AdjustmentModel::default();
    if let Some(slot) = slot(&mut only, field) {
        *slot = points.clone();
    }
    let written = serialize_tone_curves(&only, indent);
    match rdf {
        "rdf:" => written,
        _ => written
            .replace("<rdf:", &format!("<{rdf}"))
            .replace("</rdf:", &format!("</{rdf}")),
    }
}

fn slot<'a>(model: &'a mut AdjustmentModel, field: &str) -> Option<&'a mut ToneCurve> {
    Some(match field {
        "tone_curve_luma" => &mut model.tone_curve_luma,
        "tone_curve_red" => &mut model.tone_curve_red,
        "tone_curve_green" => &mut model.tone_curve_green,
        "tone_curve_blue" => &mut model.tone_curve_blue,
        "display_tone_curve_luma" => &mut model.display_tone_curve_luma,
        "display_tone_curve_red" => &mut model.display_tone_curve_red,
        "display_tone_curve_green" => &mut model.display_tone_curve_green,
        "display_tone_curve_blue" => &mut model.display_tone_curve_blue,
        "color_curve_hue_vs_hue" => &mut model.color_curve_hue_vs_hue,
        "color_curve_hue_vs_sat" => &mut model.color_curve_hue_vs_sat,
        "color_curve_hue_vs_luma" => &mut model.color_curve_hue_vs_luma,
        "color_curve_luma_vs_sat" => &mut model.color_curve_luma_vs_sat,
        "color_curve_sat_vs_sat" => &mut model.color_curve_sat_vs_sat,
        "color_curve_sat_vs_luma" => &mut model.color_curve_sat_vs_luma,
        _ => return None,
    })
}

/// The RDF prefix bound where `node` stands, with its colon; empty when RDF is the
/// default namespace there.
fn rdf_prefix(node: &Node<'_, '_>) -> String {
    node.lookup_prefix(RDF)
        .filter(|prefix| !prefix.is_empty())
        .map_or_else(String::new, |prefix| format!("{prefix}:"))
}

/// The qualified name the element opening at `at` was written with.
fn written_name(source: &str, at: usize) -> &str {
    let name = source[at..].trim_start_matches('<');
    let end = name
        .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .unwrap_or(name.len());
    &name[..end]
}

/// `written`, an element named `wire`, under the name its place already binds: an
/// earlier description may bind the namespace to another prefix than the last one does.
fn renamed(written: &str, wire: &str, name: &str) -> String {
    if name == wire || name.is_empty() {
        return written.to_owned();
    }
    written
        .replacen(&format!("<{wire}"), &format!("<{name}"), 1)
        .replace(&format!("</{wire}>"), &format!("</{name}>"))
}

/// The whitespace that opens the line `at` sits on.
pub(super) fn line_indent(source: &str, at: usize) -> &str {
    let line_start = source[..at].rfind('\n').map_or(0, |newline| newline + 1);
    let lead = &source[line_start..at];
    &lead[..lead.len() - lead.trim_start().len()]
}

/// `range` widened back over the whitespace before it, so a removed element takes its
/// line with it.
pub(super) fn with_leading_space(source: &str, range: Range<usize>) -> Range<usize> {
    let before = &source[..range.start];
    before.trim_end_matches(char::is_whitespace).len()..range.end
}

/// What saving `model` over `source` does to the curve elements: the in-place changes,
/// and the elements for curves the source has no element for yet, at `child_indent`.
pub(super) fn changes(
    source: &str,
    descriptions: &[Node<'_, '_>],
    original: &AdjustmentModel,
    model: &AdjustmentModel,
    child_indent: &str,
) -> (Vec<(Range<usize>, String)>, Vec<String>) {
    let rdf = descriptions.last().map_or_else(String::new, rdf_prefix);
    let mut edits = Vec::new();
    let mut added = Vec::new();
    for (field, wire) in TRANSFER_XMP_ELEMENTS {
        let (Some(now), Some(was)) = (curve(model, field), curve(original, field)) else {
            continue;
        };
        let elements: Vec<Node<'_, '_>> = descriptions
            .iter()
            .flat_map(|description| description.children())
            .filter(|child| {
                child.is_element()
                    && key(child.tag_name().namespace(), child.tag_name().name()).as_deref()
                        == Some(*wire)
            })
            .collect();
        if now == was {
            continue;
        }
        let Some((last, earlier)) = elements.split_last() else {
            if !now.is_identity() {
                added.push(block(field, now, child_indent, &rdf));
            }
            continue;
        };
        edits.extend(
            earlier
                .iter()
                .map(|element| (with_leading_space(source, element.range()), String::new())),
        );
        let range = last.range();
        edits.push(if now.is_identity() {
            (with_leading_space(source, range), String::new())
        } else {
            let indent = line_indent(source, range.start);
            let written = block(field, now, indent, &rdf_prefix(last));
            let named = renamed(
                written.trim_start(),
                wire,
                written_name(source, range.start),
            );
            (range, named)
        });
    }
    (edits, added)
}
