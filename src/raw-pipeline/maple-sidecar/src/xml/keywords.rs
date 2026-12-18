//! Keywords, the `dc:subject` bag. They are not part of the develop model, so they live
//! in the document's retained XML: read from it, and written by replacing the bag where
//! it stood, or placing a new one in the last description. Every other byte is kept.
use std::ops::Range;

use roxmltree::{Document, Node};

use super::{curves::line_indent, descriptions, replace, start_tag_end, RDF};
use crate::SidecarError;

const DC: &str = "http://purl.org/dc/elements/1.1/";

/// Blank entries dropped and repeats removed, first occurrence kept, as every reader does.
pub(crate) fn tidy<'a>(keywords: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    keywords
        .into_iter()
        .map(str::trim)
        .filter(|keyword| !keyword.is_empty())
        .fold(Vec::new(), |mut kept, keyword| {
            if !kept.iter().any(|seen| seen == keyword) {
                kept.push(keyword.to_owned());
            }
            kept
        })
}

/// The descriptions of the photo itself: those sharing the first one's `rdf:about`. A
/// description of another resource is foreign and stays untouched.
fn own<'a, 'input>(descriptions: Vec<Node<'a, 'input>>) -> Vec<Node<'a, 'input>> {
    let about = |node: &Node<'_, '_>| node.attribute((RDF, "about")).unwrap_or("").to_owned();
    let subject = descriptions.first().map(about);
    descriptions
        .into_iter()
        .filter(|description| Some(about(description)) == subject)
        .collect()
}

fn subjects<'a, 'input>(descriptions: &[Node<'a, 'input>]) -> Vec<Node<'a, 'input>> {
    descriptions
        .iter()
        .flat_map(|description| description.children())
        .filter(|child| child.has_tag_name((DC, "subject")))
        .collect()
}

fn parsed(source: &str) -> Result<Document<'_>, SidecarError> {
    Document::parse(source).map_err(|error| SidecarError::Invalid(error.to_string()))
}

pub(crate) fn read(source: &str) -> Result<Vec<String>, SidecarError> {
    let document = parsed(source)?;
    let subjects = subjects(&own(descriptions(&document)));
    Ok(tidy(
        subjects
            .iter()
            .flat_map(|subject| subject.descendants())
            .filter(|node| node.has_tag_name((RDF, "li")))
            .filter_map(|item| item.text()),
    ))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn bag(keywords: &[String], indent: &str, rdf: &str) -> String {
    let items: String = keywords
        .iter()
        .map(|keyword| format!("{indent}    <{rdf}:li>{}</{rdf}:li>\n", escape(keyword)))
        .collect();
    format!("\n{indent}  <{rdf}:Bag>\n{items}{indent}  </{rdf}:Bag>\n{indent}")
}

fn block(keywords: &[String], indent: &str, dc: &str, rdf: &str) -> String {
    format!(
        "<{dc}:subject>{}</{dc}:subject>",
        bag(keywords, indent, rdf)
    )
}

/// The element's content replaced by a fresh bag. Its start tag stays as written, so a
/// namespace declared there stays bound.
fn refilled(
    source: &str,
    subject: Node<'_, '_>,
    keywords: &[String],
) -> Result<(Range<usize>, String), SidecarError> {
    let range = subject.range();
    let element = &source[range.clone()];
    let tag_end = start_tag_end(element)?;
    let rdf = subject
        .lookup_prefix(RDF)
        .ok_or_else(|| SidecarError::Invalid("XMP has no RDF prefix".into()))?;
    let content = bag(keywords, line_indent(source, range.start), rdf);
    let tag = &element[..tag_end];
    Ok(match tag.strip_suffix("/>") {
        Some(open) => {
            let name = element_name(tag);
            (range, format!("{}>{content}</{name}>", open.trim_end()))
        }
        None => {
            let close = element.rfind("</").unwrap_or(element.len());
            (range.start + tag_end..range.start + close, content)
        }
    })
}

/// `range` with the whitespace before it, so a removed element takes its line along.
fn with_leading_space(source: &str, range: Range<usize>) -> Range<usize> {
    let lead = source[..range.start]
        .trim_end_matches(char::is_whitespace)
        .len();
    lead..range.end
}

fn element_name(tag: &str) -> &str {
    let end = tag[1..]
        .find(|ch: char| ch.is_whitespace() || ch == '/' || ch == '>')
        .map_or(tag.len(), |offset| offset + 1);
    &tag[1..end]
}

/// Where a new bag goes in `description`, and the text that puts it there.
fn placed(
    source: &str,
    description: Node<'_, '_>,
    keywords: &[String],
) -> Result<Vec<(Range<usize>, String)>, SidecarError> {
    let start = description.range().start;
    let tag_end = start + start_tag_end(&source[start..])?;
    let tag = &source[start..tag_end];
    let rdf = description
        .lookup_prefix(RDF)
        .ok_or_else(|| SidecarError::Invalid("XMP has no RDF prefix".into()))?;
    let declared = description.lookup_prefix(DC);
    if declared.is_none() && description.lookup_namespace_uri(Some("dc")).is_some() {
        return Err(SidecarError::Invalid(
            "The dc namespace prefix is bound to a foreign URI".into(),
        ));
    }
    let dc = declared.unwrap_or("dc");
    let declaration = match declared {
        Some(_) => String::new(),
        None => format!("\n      xmlns:dc=\"{DC}\""),
    };
    let own_indent = line_indent(source, start);
    let first = description.children().find(|child| child.is_element());
    let indent = first.map_or_else(
        || format!("{own_indent}  "),
        |child| line_indent(source, child.range().start).to_owned(),
    );
    let bag = block(keywords, &indent, dc, rdf);
    if tag.ends_with("/>") {
        let closed = format!(
            "{declaration}>\n{indent}{bag}\n{own_indent}</{}>",
            element_name(tag)
        );
        return Ok(vec![(tag_end - 2..tag_end, closed)]);
    }
    // After the title, creator and description, the slot every writer gives the bag.
    let before = description
        .children()
        .filter(|child| child.is_element())
        .take_while(|child| {
            ["title", "creator", "description"]
                .iter()
                .any(|name| child.has_tag_name((DC, *name)))
        })
        .last();
    let at = before.map_or(tag_end, |child| child.range().end);
    Ok([
        (!declaration.is_empty()).then(|| (tag_end - 1..tag_end - 1, declaration)),
        Some((at..at, format!("\n{indent}{bag}"))),
    ]
    .into_iter()
    .flatten()
    .collect())
}

pub(crate) fn write(source: &str, keywords: &[String]) -> Result<String, SidecarError> {
    let keywords = tidy(keywords.iter().map(String::as_str));
    let document = parsed(source)?;
    let descriptions = own(descriptions(&document));
    let Some(last) = descriptions.last().copied() else {
        return Err(SidecarError::Invalid("XMP has no RDF description".into()));
    };
    let subjects = subjects(&descriptions);
    let removed =
        |subject: &Node<'_, '_>| (with_leading_space(source, subject.range()), String::new());
    let changes = match (subjects.split_first(), keywords.is_empty()) {
        (None, true) => return Ok(source.to_owned()),
        (None, false) => placed(source, last, &keywords)?,
        (Some(_), true) => subjects.iter().map(removed).collect(),
        (Some((kept, repeats)), false) => std::iter::once(refilled(source, *kept, &keywords)?)
            .chain(repeats.iter().map(removed))
            .collect(),
    };
    Ok(replace(source, changes))
}
