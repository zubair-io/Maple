//! The descriptive text every Maple app edits: title, creator, caption and copyright.
use super::lists::{self, Shape};
use crate::SidecarError;

/// A one-value text property of the photo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextField {
    Title,
    Creator,
    Caption,
    Copyright,
}

impl TextField {
    pub const ALL: [TextField; 4] = [
        TextField::Title,
        TextField::Creator,
        TextField::Caption,
        TextField::Copyright,
    ];

    fn shape(self) -> Shape {
        match self {
            TextField::Title => Shape {
                name: "title",
                container: "Alt",
                language: true,
                after: &[],
            },
            TextField::Creator => Shape {
                name: "creator",
                container: "Seq",
                language: false,
                after: &["title"],
            },
            TextField::Caption => Shape {
                name: "description",
                container: "Alt",
                language: true,
                after: &["title", "creator"],
            },
            TextField::Copyright => Shape {
                name: "rights",
                container: "Alt",
                language: true,
                after: &["title", "creator", "description", "subject"],
            },
        }
    }
}

/// The default-language value, or the first one written; none when the property is absent.
pub(crate) fn read(source: &str, field: TextField) -> Result<Option<String>, SidecarError> {
    let items = lists::read(source, &field.shape())?;
    let chosen = items
        .iter()
        .find(|(_, default)| *default)
        .or_else(|| items.first());
    Ok(chosen
        .map(|(text, _)| text.trim().to_owned())
        .filter(|text| !text.is_empty()))
}

/// Blank text removes the property.
pub(crate) fn write(source: &str, field: TextField, text: &str) -> Result<String, SidecarError> {
    let values: Vec<String> = Some(text.trim())
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .into_iter()
        .collect();
    lists::write(source, &field.shape(), &values)
}
