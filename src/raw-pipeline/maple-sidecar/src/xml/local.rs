//! The local adjustments (masks): nested child elements in the shape raw-core's own
//! serializer writes. A save that left the layers alone keeps their authored bytes; one
//! that changed them replaces Maple's four containers as a whole, because the layer order
//! spans them. Lightroom's `crs:PaintBasedCorrections` is not Maple's and is never touched.
use std::ops::Range;

use raw_core::{types::adjustment::AdjustmentModel, xmp::serialize_local_adjustments};
use roxmltree::Node;

use super::{curves::with_leading_space, key, RDF};

const CONTAINERS: [&str; 4] = [
    "crs:GradientBasedCorrections",
    "crs:CircularGradientBasedCorrections",
    "papp:BrushCorrections",
    "crs:MaskGroupBasedCorrections",
];

pub(super) fn changes(
    source: &str,
    descriptions: &[Node<'_, '_>],
    original: &AdjustmentModel,
    model: &AdjustmentModel,
    child_indent: &str,
) -> (Vec<(Range<usize>, String)>, Vec<String>) {
    if model.local_adjustments == original.local_adjustments {
        return Default::default();
    }
    let removed = descriptions
        .iter()
        .flat_map(|description| description.children())
        .filter(|child| {
            child.is_element()
                && key(child.tag_name().namespace(), child.tag_name().name())
                    .is_some_and(|name| CONTAINERS.contains(&name.as_str()))
        })
        .map(|element| (with_leading_space(source, element.range()), String::new()))
        .collect();
    let written = serialize_local_adjustments(model, child_indent);
    let rdf = descriptions
        .last()
        .and_then(|description| description.lookup_prefix(RDF))
        .filter(|prefix| !prefix.is_empty() && *prefix != "rdf");
    let written = match rdf {
        Some(prefix) => written
            .replace("<rdf:", &format!("<{prefix}:"))
            .replace("</rdf:", &format!("</{prefix}:")),
        None => written,
    };
    let added = (!written.is_empty()).then_some(written);
    (removed, added.into_iter().collect())
}
