//! One-value text properties every writer keeps as an attribute of the description
//! (`photoshop:Headline`, `Iptc4xmpCore:Location`). Like the lists they live in the
//! document's retained XML; a writer's element form is read and replaced as well.
use std::ops::Range;

use roxmltree::Node;

use super::lists::{bound, own, parsed, Space};
use super::{curves::with_leading_space, descriptions, replace, start_tag_end};
use crate::SidecarError;

pub(crate) struct Plain {
    pub space: Space,
    pub name: &'static str,
}

fn elements<'a, 'input>(description: Node<'a, 'input>, plain: &Plain) -> Vec<Node<'a, 'input>> {
    description
        .children()
        .filter(|child| child.has_tag_name((plain.space.uri, plain.name)))
        .collect()
}

pub(crate) fn read(source: &str, plain: &Plain) -> Result<Option<String>, SidecarError> {
    let document = parsed(source)?;
    Ok(own(descriptions(&document))
        .iter()
        .rev()
        .find_map(|description| {
            description
                .attribute((plain.space.uri, plain.name))
                .or_else(|| {
                    elements(*description, plain)
                        .first()
                        .and_then(|element| element.text())
                })
        })
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty()))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\n', "&#10;")
}

fn removals(source: &str, description: Node<'_, '_>, plain: &Plain) -> Vec<(Range<usize>, String)> {
    let attributes = description
        .attributes()
        .filter(|attribute| {
            attribute.namespace() == Some(plain.space.uri) && attribute.name() == plain.name
        })
        .map(|attribute| with_leading_space(source, attribute.range()));
    let children = elements(description, plain)
        .into_iter()
        .map(|element| with_leading_space(source, element.range()));
    attributes
        .chain(children)
        .map(|range| (range, String::new()))
        .collect()
}

/// Replaces the property; blank text removes it.
pub(crate) fn write(source: &str, plain: &Plain, text: &str) -> Result<String, SidecarError> {
    let document = parsed(source)?;
    let descriptions = own(descriptions(&document));
    let Some(last) = descriptions.last().copied() else {
        return Err(SidecarError::Invalid("XMP has no RDF description".into()));
    };
    let removed: Vec<(Range<usize>, String)> = descriptions
        .iter()
        .flat_map(|description| removals(source, *description, plain))
        .collect();
    let text = text.trim();
    if text.is_empty() && removed.is_empty() {
        return Ok(source.to_owned());
    }
    let start = last.range().start;
    let tag_end = start + start_tag_end(&source[start..])?;
    let close = if source[start..tag_end].ends_with("/>") {
        tag_end - 2
    } else {
        tag_end - 1
    };
    let (prefix, declaration) = bound(last, &plain.space)?;
    let added = (!text.is_empty()).then(|| {
        (
            close..close,
            format!(
                "{declaration}\n      {prefix}:{}=\"{}\"",
                plain.name,
                escape(text)
            ),
        )
    });
    Ok(replace(source, removed.into_iter().chain(added).collect()))
}
