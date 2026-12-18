//! The list properties (`dc:subject`, `dc:title`, `dc:creator`, `dc:description`,
//! `dc:rights`, `xmpRights:UsageTerms`). They are not part of the develop model, so they live
//! in the document's retained XML: read from it, and written by replacing the list where
//! it stood, or placing a new one in the last description. Every other byte is kept.
use std::ops::Range;

use roxmltree::{Document, Node};

use super::{curves::line_indent, descriptions, replace, start_tag_end, RDF};
use crate::SidecarError;

const DC: &str = "http://purl.org/dc/elements/1.1/";
const XML: &str = "http://www.w3.org/XML/1998/namespace";

/// A namespace and the prefix Maple declares for it where a document has none.
pub(crate) struct Space {
    pub uri: &'static str,
    pub prefix: &'static str,
}

pub(crate) const DUBLIN_CORE: Space = Space {
    uri: DC,
    prefix: "dc",
};

/// One list property: its element, the RDF container it holds, and the `dc` elements
/// every writer puts ahead of it.
pub(crate) struct Shape {
    pub space: Space,
    pub name: &'static str,
    pub container: &'static str,
    pub language: bool,
    pub after: &'static [&'static str],
}

/// The descriptions of the photo itself: those sharing the first one's `rdf:about`. A
/// description of another resource is foreign and stays untouched.
pub(crate) fn own<'a, 'input>(descriptions: Vec<Node<'a, 'input>>) -> Vec<Node<'a, 'input>> {
    let about = |node: &Node<'_, '_>| node.attribute((RDF, "about")).unwrap_or("").to_owned();
    let subject = descriptions.first().map(about);
    descriptions
        .into_iter()
        .filter(|description| Some(about(description)) == subject)
        .collect()
}

fn elements<'a, 'input>(descriptions: &[Node<'a, 'input>], shape: &Shape) -> Vec<Node<'a, 'input>> {
    descriptions
        .iter()
        .flat_map(|description| description.children())
        .filter(|child| child.has_tag_name((shape.space.uri, shape.name)))
        .collect()
}

pub(crate) fn parsed(source: &str) -> Result<Document<'_>, SidecarError> {
    Document::parse(source).map_err(|error| SidecarError::Invalid(error.to_string()))
}

/// Every item of the property, in document order, with whether it is the default
/// language alternative.
pub(crate) fn read(source: &str, shape: &Shape) -> Result<Vec<(String, bool)>, SidecarError> {
    let document = parsed(source)?;
    Ok(elements(&own(descriptions(&document)), shape)
        .iter()
        .flat_map(|element| element.descendants())
        .filter(|node| node.has_tag_name((RDF, "li")))
        .filter_map(|item| {
            let default = item.attribute((XML, "lang")) == Some("x-default");
            Some((item.text()?.to_owned(), default))
        })
        .collect())
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// What goes ahead of an RDF element's name where `node` stands: its prefix and a
/// colon, or nothing in a document that makes RDF the default namespace.
fn rdf_tag(node: Node<'_, '_>) -> Result<String, SidecarError> {
    match node.lookup_prefix(RDF).filter(|prefix| !prefix.is_empty()) {
        Some(prefix) => Ok(format!("{prefix}:")),
        None if node.lookup_namespace_uri(None) == Some(RDF) => Ok(String::new()),
        None => Err(SidecarError::Invalid("XMP has no RDF prefix".into())),
    }
}

fn container(values: &[String], shape: &Shape, indent: &str, rdf: &str) -> String {
    let language = if shape.language {
        " xml:lang=\"x-default\""
    } else {
        ""
    };
    let kind = shape.container;
    let items: String = values
        .iter()
        .map(|value| {
            format!(
                "{indent}    <{rdf}li{language}>{}</{rdf}li>\n",
                escape(value)
            )
        })
        .collect();
    format!("\n{indent}  <{rdf}{kind}>\n{items}{indent}  </{rdf}{kind}>\n{indent}")
}

fn block(values: &[String], shape: &Shape, indent: &str, dc: &str, rdf: &str) -> String {
    let name = shape.name;
    format!(
        "<{dc}:{name}>{}</{dc}:{name}>",
        container(values, shape, indent, rdf)
    )
}

/// The element's content replaced by a fresh list. Its start tag stays as written, so a
/// namespace declared there stays bound.
fn refilled(
    source: &str,
    element: Node<'_, '_>,
    values: &[String],
    shape: &Shape,
) -> Result<(Range<usize>, String), SidecarError> {
    let node = element;
    let range = node.range();
    let element = &source[range.clone()];
    let tag_end = start_tag_end(element)?;
    let rdf = rdf_tag(node)?;
    let content = container(values, shape, line_indent(source, range.start), &rdf);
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

/// The prefix `space` goes by at `node`, and the declaration to add when it has none.
pub(crate) fn bound(node: Node<'_, '_>, space: &Space) -> Result<(String, String), SidecarError> {
    let declared = node
        .lookup_prefix(space.uri)
        .filter(|prefix| !prefix.is_empty());
    match declared {
        Some(prefix) => Ok((prefix.to_owned(), String::new())),
        None if node.lookup_namespace_uri(Some(space.prefix)).is_some() => {
            Err(SidecarError::Invalid(format!(
                "The {} namespace prefix is bound to a foreign URI",
                space.prefix
            )))
        }
        None => Ok((
            space.prefix.to_owned(),
            format!("\n      xmlns:{}=\"{}\"", space.prefix, space.uri),
        )),
    }
}

/// Where a new list goes in `description`, and the text that puts it there.
fn placed(
    source: &str,
    description: Node<'_, '_>,
    values: &[String],
    shape: &Shape,
) -> Result<Vec<(Range<usize>, String)>, SidecarError> {
    let start = description.range().start;
    let tag_end = start + start_tag_end(&source[start..])?;
    let tag = &source[start..tag_end];
    let rdf = rdf_tag(description)?;
    let (dc, declaration) = bound(description, &shape.space)?;
    let own_indent = line_indent(source, start);
    let first = description.children().find(|child| child.is_element());
    let indent = first.map_or_else(
        || format!("{own_indent}  "),
        |child| line_indent(source, child.range().start).to_owned(),
    );
    let bag = block(values, shape, &indent, &dc, &rdf);
    if tag.ends_with("/>") {
        let closed = format!(
            "{declaration}>\n{indent}{bag}\n{own_indent}</{}>",
            element_name(tag)
        );
        return Ok(vec![(tag_end - 2..tag_end, closed)]);
    }
    let before = description
        .children()
        .filter(|child| child.is_element())
        .take_while(|child| {
            shape
                .after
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

/// Replaces the property's items; none removes the element.
pub(crate) fn write(
    source: &str,
    shape: &Shape,
    values: &[String],
) -> Result<String, SidecarError> {
    let document = parsed(source)?;
    let descriptions = own(descriptions(&document));
    let Some(last) = descriptions.last().copied() else {
        return Err(SidecarError::Invalid("XMP has no RDF description".into()));
    };
    let found = elements(&descriptions, shape);
    let removed =
        |element: &Node<'_, '_>| (with_leading_space(source, element.range()), String::new());
    let changes = match (found.split_first(), values.is_empty()) {
        (None, true) => return Ok(source.to_owned()),
        (None, false) => placed(source, last, values, shape)?,
        (Some(_), true) => found.iter().map(removed).collect(),
        (Some((kept, repeats)), false) => std::iter::once(refilled(source, *kept, values, shape)?)
            .chain(repeats.iter().map(removed))
            .collect(),
    };
    Ok(replace(source, changes))
}
