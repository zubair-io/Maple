//! Keywords, the `dc:subject` bag.
use super::lists::{self, Shape, DUBLIN_CORE};
use crate::SidecarError;

const SUBJECT: Shape = Shape {
    space: DUBLIN_CORE,
    name: "subject",
    container: "Bag",
    language: false,
    after: &["title", "creator", "description"],
};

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

pub(crate) fn read(source: &str) -> Result<Vec<String>, SidecarError> {
    let items = lists::read(source, &SUBJECT)?;
    Ok(tidy(items.iter().map(|(keyword, _)| keyword.as_str())))
}

pub(crate) fn write(source: &str, keywords: &[String]) -> Result<String, SidecarError> {
    lists::write(source, &SUBJECT, &tidy(keywords.iter().map(String::as_str)))
}
