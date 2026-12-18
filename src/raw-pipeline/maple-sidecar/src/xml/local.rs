//! The local adjustments (masks) and the repair spots: nested child elements in the shape
//! raw-core's own serializers write. A save that left a list alone keeps its authored
//! bytes. One that changed it rewrites the corrections Maple reads and keeps every other
//! one where it stood: a Lightroom subject mask has no Maple recipe and a Lightroom
//! brushed repair is not a circle, so the reader skips them and the writer must not drop
//! them. Lightroom's `crs:PaintBasedCorrections` is not one of Maple's containers and is
//! never touched.
use std::ops::Range;

use raw_core::{
    types::adjustment::AdjustmentModel,
    xmp::{serialize_local_adjustments, serialize_retouch_areas},
};
use roxmltree::Node;

use super::{
    curves::{line_indent, with_leading_space},
    key, RDF,
};

struct Family {
    containers: &'static [&'static str],
    count: fn(&AdjustmentModel) -> usize,
    serialize: fn(&AdjustmentModel, &str) -> String,
}

const FAMILIES: [Family; 2] = [
    Family {
        containers: &[
            "crs:GradientBasedCorrections",
            "crs:CircularGradientBasedCorrections",
            "papp:BrushCorrections",
            "crs:MaskGroupBasedCorrections",
        ],
        count: |model| model.local_adjustments.len(),
        serialize: serialize_local_adjustments,
    },
    Family {
        containers: &["crs:RetouchAreas"],
        count: |model| model.retouch_spots.len(),
        serialize: serialize_retouch_areas,
    },
];

fn named(node: &Node<'_, '_>) -> Option<String> {
    key(node.tag_name().namespace(), node.tag_name().name())
}

/// Whether the reader makes an entry of the correction at `item`: the list is one
/// shorter without it.
fn read(source: &str, item: &Range<usize>, family: &Family, entries: usize) -> bool {
    let without = [&source[..item.start], &source[item.end..]].concat();
    super::parse(&without).map_or(true, |(model, _)| (family.count)(&model) != entries)
}

/// `container`'s whole element in the serializer's output, and the corrections in it.
fn written<'a>(serialized: &'a str, container: &str) -> Option<(&'a str, &'a str)> {
    let (open, close) = (format!("<{container}>"), format!("</{container}>"));
    let start = serialized.find(&open)?;
    let end = serialized[start..].find(&close)? + start + close.len();
    let line = serialized[..start].rfind('\n').map_or(0, |at| at + 1);
    let block = &serialized[line..end];
    let first = block.find("<rdf:Seq>")? + "<rdf:Seq>".len();
    let last = block.rfind("</rdf:Seq>")?;
    Some((block, block[first..last].trim()))
}

pub(super) fn changes(
    source: &str,
    descriptions: &[Node<'_, '_>],
    original: &AdjustmentModel,
    model: &AdjustmentModel,
    child_indent: &str,
) -> (Vec<(Range<usize>, String)>, Vec<String>) {
    let changed = [
        model.local_adjustments != original.local_adjustments,
        model.retouch_spots != original.retouch_spots,
    ];
    FAMILIES
        .iter()
        .zip(changed)
        .filter(|(_, changed)| *changed)
        .map(|(family, _)| rewritten(source, descriptions, original, model, child_indent, family))
        .fold(Default::default(), |(mut edits, mut added), (more, new)| {
            edits.extend(more);
            added.extend(new);
            (edits, added)
        })
}

fn rewritten(
    source: &str,
    descriptions: &[Node<'_, '_>],
    original: &AdjustmentModel,
    model: &AdjustmentModel,
    child_indent: &str,
    family: &Family,
) -> (Vec<(Range<usize>, String)>, Vec<String>) {
    let tag = descriptions
        .last()
        .and_then(|description| description.lookup_prefix(RDF))
        .filter(|prefix| !prefix.is_empty())
        .map_or_else(String::new, |prefix| format!("{prefix}:"));
    let in_document = |text: &str| {
        text.replace("<rdf:", &format!("<{tag}"))
            .replace("</rdf:", &format!("</{tag}"))
    };
    let serialized = (family.serialize)(model, child_indent);
    let entries = (family.count)(original);
    let mut pending: Vec<&str> = family.containers.to_vec();
    let mut edits = Vec::new();
    let elements = descriptions
        .iter()
        .flat_map(|description| description.children())
        .filter(|child| child.is_element());
    for element in elements {
        let Some(name) = named(&element).filter(|name| family.containers.contains(&name.as_str()))
        else {
            continue;
        };
        let sequence = element.children().find(|child| child.is_element());
        let items: Vec<Range<usize>> = sequence
            .iter()
            .flat_map(|sequence| sequence.children())
            .filter(|child| child.is_element())
            .map(|item| item.range())
            .collect();
        let (ours, kept): (Vec<_>, Vec<_>) = items
            .into_iter()
            .partition(|item| read(source, item, family, entries));
        let Some(sequence) = sequence.filter(|_| !kept.is_empty()) else {
            edits.push((with_leading_space(source, element.range()), String::new()));
            continue;
        };
        edits.extend(
            ours.into_iter()
                .map(|item| (with_leading_space(source, item), String::new())),
        );
        let slot = pending.iter().position(|container| *container == name);
        let fresh = slot.and_then(|slot| written(&serialized, pending.remove(slot)));
        let close = source[sequence.range()]
            .rfind("</")
            .map(|at| at + sequence.range().start);
        if let Some(((_, corrections), close)) = fresh.zip(close) {
            let indent = line_indent(source, close);
            edits.push((
                close..close,
                format!("{}\n{indent}", in_document(corrections)),
            ));
        }
    }
    let added = pending
        .into_iter()
        .filter_map(|container| written(&serialized, container))
        .map(|(block, _)| in_document(block))
        .collect();
    (edits, added)
}
