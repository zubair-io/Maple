//! The local adjustments (masks) and the repair spots: nested child elements in the shape
//! raw-core's own serializers write. A save that left a list alone keeps its authored
//! bytes. One that changed it writes only the entries that changed: a correction whose
//! entry the save left alone keeps its bytes, and with them any field Maple does not
//! model. An edited correction is written anew and takes those fields along. A correction the reader skips stays where it stood too: a Lightroom subject
//! mask has no Maple recipe and a Lightroom brushed repair is not a circle. Lightroom's
//! `crs:PaintBasedCorrections` is not one of Maple's containers and is never touched.
use std::ops::Range;

use raw_core::{
    types::adjustment::AdjustmentModel,
    xmp::{serialize_local_adjustments, serialize_retouch_areas},
};
use roxmltree::Node;

use super::{
    curves::{line_indent, with_leading_space},
    key, start_tag_end, CRS, PAPP, RDF,
};

struct Family {
    containers: &'static [&'static str],
    count: fn(&AdjustmentModel) -> usize,
    /// The model with entry `index` as its whole list.
    only: fn(&AdjustmentModel, usize) -> AdjustmentModel,
    same: fn(&AdjustmentModel, &AdjustmentModel) -> bool,
    /// Whether two one-entry models hold one correction before and after an edit: it
    /// kept its place or its settings. Corrections carry no identity of their own.
    kin: fn(&AdjustmentModel, &AdjustmentModel) -> bool,
    /// A read-only older container the reader falls back to when the others are empty.
    legacy: Option<&'static str>,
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
        only: |model, index| AdjustmentModel {
            local_adjustments: vec![model.local_adjustments[index].clone()],
            ..model.clone()
        },
        same: |left, right| left.local_adjustments == right.local_adjustments,
        kin: |left, right| {
            let (left, right) = (&left.local_adjustments[0], &right.local_adjustments[0]);
            left.mask == right.mask || left.adjustments == right.adjustments
        },
        legacy: None,
        serialize: serialize_local_adjustments,
    },
    Family {
        containers: &["crs:RetouchAreas"],
        count: |model| model.retouch_spots.len(),
        only: |model, index| AdjustmentModel {
            retouch_spots: vec![model.retouch_spots[index]],
            ..model.clone()
        },
        same: |left, right| left.retouch_spots == right.retouch_spots,
        kin: |left, right| {
            let (left, right) = (left.retouch_spots[0], right.retouch_spots[0]);
            left.center == right.center || left.source == right.source
        },
        legacy: Some("crs:RetouchInfo"),
        serialize: serialize_retouch_areas,
    },
];

const ORDER: &str = "LayerOrder=\"";

fn named(node: &Node<'_, '_>) -> Option<String> {
    key(node.tag_name().namespace(), node.tag_name().name())
}

fn without(source: &str, items: &[&Range<usize>]) -> String {
    let mut cut: Vec<&Range<usize>> = items.to_vec();
    cut.sort_by_key(|item| std::cmp::Reverse(item.start));
    cut.into_iter().fold(source.to_owned(), |mut text, item| {
        text.replace_range(item.clone(), "");
        text
    })
}

/// Whether the reader makes an entry of the correction at `item`: the list is one
/// shorter without it.
fn read(source: &str, item: &Range<usize>, family: &Family, entries: usize) -> bool {
    super::parse(&without(source, &[item]))
        .map_or(true, |(model, _)| (family.count)(&model) != entries)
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

/// A correction with its place in the stack set to `order`, on its own start tag.
/// `None` when it has no such tag to carry one.
fn placed(correction: &str, prefix: &str, order: usize) -> Option<String> {
    let name = correction.find("Description")? + "Description".len();
    let end = correction[name..].find('>')? + name;
    let attribute = format!("{prefix}:{ORDER}");
    Some(match correction[name..end].find(&attribute) {
        Some(at) => {
            let value = name + at + attribute.len();
            let close = correction[value..].find('"')? + value;
            format!("{}{order}{}", &correction[..value], &correction[close..])
        }
        None => format!(
            "{} {attribute}{order}\"{}",
            &correction[..name],
            &correction[name..]
        ),
    })
}

fn body<'a, 'input>(item: Node<'a, 'input>) -> Option<Node<'a, 'input>> {
    item.children()
        .find(|child| child.is_element())
        .filter(|child| child.has_tag_name((RDF, "Description")))
}

/// `fresh` with the attributes and child elements of `old` that the serializer's own
/// writing of that correction (`reference`) lacks: the fields Maple does not model.
fn inheriting(source: &str, old: Node<'_, '_>, reference: &str, fresh: &str) -> Option<String> {
    let wrapped =
        format!("<x xmlns:rdf=\"{RDF}\" xmlns:crs=\"{CRS}\" xmlns:papp=\"{PAPP}\">{reference}</x>");
    let known = roxmltree::Document::parse(&wrapped).ok()?;
    let known = body(known.root_element().first_element_child()?)?;
    let modeled = |namespace: Option<&str>, name: &str| {
        (namespace == Some(PAPP) && ORDER.starts_with(name))
            || known
                .attributes()
                .any(|attribute| attribute.namespace() == namespace && attribute.name() == name)
            || known.children().any(|child| {
                child.tag_name().namespace() == namespace && child.tag_name().name() == name
            })
    };
    let old = body(old)?;
    let attributes: String = old
        .attributes()
        .filter(|attribute| !modeled(attribute.namespace(), attribute.name()))
        .map(|attribute| format!(" {}", &source[attribute.range()]))
        .collect();
    let children: String = old
        .children()
        .filter(|child| child.is_element())
        .filter(|child| !modeled(child.tag_name().namespace(), child.tag_name().name()))
        .map(|child| format!("{}\n", &source[child.range()]))
        .collect();
    let open = fresh.find("Description")?;
    let tag = open + start_tag_end(&fresh[open..]).ok()? - 1;
    let close = fresh
        .rfind("</rdf:Description>")
        .filter(|close| *close > tag)?;
    Some(format!(
        "{}{attributes}{}{children}{}",
        &fresh[..tag],
        &fresh[tag..close],
        &fresh[close..]
    ))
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

/// The legacy entries the reader made corrections of, to cut: the saved list is written
/// in the current containers, and what stayed would come back once that list is empty.
/// An entry the reader could not decode stays.
fn superseded(
    source: &str,
    descriptions: &[Node<'_, '_>],
    family: &Family,
    entries: usize,
) -> Vec<(Range<usize>, String)> {
    descriptions
        .iter()
        .flat_map(|description| description.children())
        .filter(|child| child.is_element() && named(child).as_deref() == family.legacy)
        .flat_map(|element| {
            let items: Vec<Range<usize>> = element
                .descendants()
                .filter(|node| node.has_tag_name((RDF, "li")))
                .map(|item| item.range())
                .collect();
            let read: Vec<Range<usize>> = items
                .iter()
                .filter(|item| read(source, item, family, entries))
                .cloned()
                .collect();
            if read.len() == items.len() && !items.is_empty() {
                vec![element.range()]
            } else {
                read
            }
        })
        .map(|cut| (with_leading_space(source, cut), String::new()))
        .collect()
}

/// The serializer's `rdf:` names as `node`'s own scope spells them.
fn spelled(node: Option<&Node<'_, '_>>, text: &str) -> String {
    let tag = node
        .and_then(|node| node.lookup_prefix(RDF))
        .filter(|prefix| !prefix.is_empty())
        .map_or_else(String::new, |prefix| format!("{prefix}:"));
    text.replace("<rdf:", &format!("<{tag}"))
        .replace("</rdf:", &format!("</{tag}"))
}

/// One of the family's containers as the document holds it.
struct Held<'a, 'input> {
    slot: usize,
    element: Node<'a, 'input>,
    sequence: Option<Node<'a, 'input>>,
    /// The corrections the reader makes entries of, and how many it skips.
    ours: Vec<Range<usize>>,
    skipped: usize,
}

/// An entry of the saved model: its container, its place in the stack and its XML.
struct Wanted {
    slot: usize,
    index: usize,
    entry: AdjustmentModel,
    correction: String,
}

fn rewritten(
    source: &str,
    descriptions: &[Node<'_, '_>],
    original: &AdjustmentModel,
    model: &AdjustmentModel,
    child_indent: &str,
    family: &Family,
) -> (Vec<(Range<usize>, String)>, Vec<String>) {
    let last = descriptions.last();
    let entries = (family.count)(original);
    let found: Vec<Wanted> = (0..(family.count)(model))
        .filter_map(|index| {
            let entry = (family.only)(model, index);
            let alone = (family.serialize)(&entry, child_indent);
            let (slot, correction) =
                family
                    .containers
                    .iter()
                    .enumerate()
                    .find_map(|(slot, container)| {
                        let (_, correction) = written(&alone, container)?;
                        Some((slot, correction.to_owned()))
                    })?;
            Some(Wanted {
                slot,
                index,
                entry,
                correction,
            })
        })
        .collect();
    // A reader takes unkeyed corrections container by container in document order, and
    // a container this save adds lands ahead of the ones that stay. So a stack in more
    // than one container always says its order.
    let keyed = found.windows(2).any(|pair| pair[0].slot != pair[1].slot);
    let wanted: Vec<Wanted> = found
        .into_iter()
        .filter_map(|wanted| {
            let correction = if keyed {
                placed(&wanted.correction, "papp", wanted.index)?
            } else {
                wanted.correction.clone()
            };
            Some(Wanted {
                correction,
                ..wanted
            })
        })
        .collect();
    let held: Vec<Held<'_, '_>> = descriptions
        .iter()
        .flat_map(|description| description.children())
        .filter(|child| child.is_element())
        .filter_map(|element| {
            let name = named(&element)?;
            let slot = family
                .containers
                .iter()
                .position(|container| *container == name)?;
            // An empty self-closing list has no inside to write into; its container is
            // written anew instead.
            let sequence = element
                .children()
                .find(|child| child.is_element())
                .filter(|sequence| !source[sequence.range()].ends_with("/>"));
            let items: Vec<Range<usize>> = sequence
                .iter()
                .flat_map(|sequence| sequence.children())
                .filter(|child| child.is_element())
                .map(|item| item.range())
                .collect();
            let count = items.len();
            let ours: Vec<Range<usize>> = items
                .into_iter()
                .filter(|item| read(source, item, family, entries))
                .collect();
            Some(Held {
                slot,
                element,
                sequence,
                skipped: count - ours.len(),
                ours,
            })
        })
        .collect();
    let superseded = superseded(source, descriptions, family, entries);
    let every: Vec<&Range<usize>> = held.iter().flat_map(|held| &held.ours).collect();
    // The entry a correction reads as, found by reading the document with no other.
    let entry_of = |item: &Range<usize>| {
        let others: Vec<&Range<usize>> = every
            .iter()
            .copied()
            .filter(|other| *other != item)
            .collect();
        super::parse(&without(source, &others))
            .ok()
            .map(|(model, _)| model)
            .filter(|model| (family.count)(model) == 1)
    };
    let mut filled = vec![false; family.containers.len()];
    let mut edits = superseded;
    for held in &held {
        let first = held.sequence.is_some() && !std::mem::replace(&mut filled[held.slot], true);
        let wanted: Vec<&Wanted> = wanted
            .iter()
            .filter(|wanted| first && wanted.slot == held.slot)
            .collect();
        let Some(sequence) = held
            .sequence
            .filter(|_| held.skipped > 0 || !wanted.is_empty())
        else {
            let whole = with_leading_space(source, held.element.range());
            edits.push((whole, String::new()));
            continue;
        };
        let close = source[sequence.range()]
            .rfind("</")
            .map_or(sequence.range().end, |at| at + sequence.range().start);
        let insert = |at: usize, fresh: &mut Vec<String>| {
            let indent = line_indent(source, at);
            let text: String = fresh
                .drain(..)
                .map(|correction| format!("{}\n{indent}", spelled(Some(&sequence), &correction)))
                .collect();
            (!text.is_empty()).then_some((at..at, text))
        };
        let read_as: Vec<Option<AdjustmentModel>> = held.ours.iter().map(entry_of).collect();
        let reference = |entry: &AdjustmentModel| {
            let alone = (family.serialize)(entry, child_indent);
            written(&alone, family.containers[held.slot]).map(|(_, text)| text.to_owned())
        };
        // Each correction written anew takes the unmodeled fields of the dropped one it
        // is an edit of, the first in the same run that kept its place or its settings.
        let heirs = |run: Range<usize>, fresh: &mut Vec<&Wanted>| -> Vec<String> {
            let mut left: Vec<usize> = run.collect();
            fresh
                .drain(..)
                .map(|wanted| {
                    let found = left.iter().position(|&at| {
                        read_as[at]
                            .as_ref()
                            .is_some_and(|read| (family.kin)(read, &wanted.entry))
                    });
                    found
                        .map(|found| left.remove(found))
                        .and_then(|at| {
                            let item = sequence
                                .children()
                                .find(|child| child.range() == held.ours[at])?;
                            let reference = reference(read_as[at].as_ref()?)?;
                            inheriting(source, item, &reference, &wanted.correction)
                        })
                        .unwrap_or_else(|| wanted.correction.clone())
                })
                .collect()
        };
        let mut next = 0;
        let mut fresh: Vec<&Wanted> = Vec::new();
        for wanted in wanted {
            let found = read_as[next..].iter().position(|read| {
                read.as_ref()
                    .is_some_and(|read| (family.same)(read, &wanted.entry))
            });
            let kept = found.and_then(|ahead| {
                let item = &held.ours[next + ahead];
                let text = match (keyed, sequence.lookup_prefix(PAPP)) {
                    (false, _) => None,
                    (true, Some(prefix)) => {
                        Some(placed(&source[item.clone()], prefix, wanted.index)?)
                    }
                    (true, None) => return None,
                };
                Some((next + ahead, text))
            });
            let Some((at, text)) = kept else {
                fresh.push(wanted);
                continue;
            };
            let dropped = held.ours[next..at].iter();
            edits.extend(
                dropped.map(|item| (with_leading_space(source, item.clone()), String::new())),
            );
            let mut written = heirs(next..at, &mut fresh);
            edits.extend(insert(held.ours[at].start, &mut written));
            edits.extend(text.map(|text| (held.ours[at].clone(), text)));
            next = at + 1;
        }
        let dropped = held.ours[next..].iter();
        edits.extend(dropped.map(|item| (with_leading_space(source, item.clone()), String::new())));
        let mut written = heirs(next..held.ours.len(), &mut fresh);
        edits.extend(insert(close, &mut written));
    }
    let added = family
        .containers
        .iter()
        .enumerate()
        .zip(filled)
        .filter(|(_, filled)| !filled)
        .filter_map(|((slot, container), _)| {
            let corrections: Vec<&str> = wanted
                .iter()
                .filter(|wanted| wanted.slot == slot)
                .map(|wanted| wanted.correction.as_str())
                .collect();
            (!corrections.is_empty()).then(|| {
                let items = corrections.join(&format!("\n{child_indent}    "));
                let block = format!(
                    "{child_indent}<{container}>\n{child_indent}  <rdf:Seq>\n{child_indent}    \
                     {items}\n{child_indent}  </rdf:Seq>\n{child_indent}</{container}>"
                );
                spelled(last, &block)
            })
        })
        .collect();
    (edits, added)
}
