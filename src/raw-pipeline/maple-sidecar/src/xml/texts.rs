//! The descriptive text every Maple app edits: the Dublin Core lists, the usage terms
//! and the IPTC attributes.
use super::lists::{self, Shape, Space, DUBLIN_CORE};
use super::plain::{self, Plain};
use crate::SidecarError;

const PHOTOSHOP: &str = "http://ns.adobe.com/photoshop/1.0/";
const IPTC: &str = "http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/";
const RIGHTS: &str = "http://ns.adobe.com/xap/1.0/rights/";

/// A one-value text property of the photo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextField {
    Title,
    Creator,
    Caption,
    Copyright,
    /// `True` for a copyrighted photo and `False` for one in the public domain.
    CopyrightStatus,
    Headline,
    JobTitle,
    Credit,
    Source,
    Instructions,
    UsageTerms,
    Sublocation,
    City,
    State,
    Country,
    CountryCode,
}

enum Slot {
    List(Shape),
    Plain(Plain),
}

fn dublin(name: &'static str, container: &'static str, after: &'static [&'static str]) -> Slot {
    Slot::List(Shape {
        space: DUBLIN_CORE,
        name,
        container,
        language: container == "Alt",
        after,
    })
}

fn plain(uri: &'static str, prefix: &'static str, name: &'static str) -> Slot {
    Slot::Plain(Plain {
        space: Space { uri, prefix },
        name,
    })
}

fn photoshop(name: &'static str) -> Slot {
    plain(PHOTOSHOP, "photoshop", name)
}

impl TextField {
    pub const ALL: [TextField; 16] = [
        TextField::Title,
        TextField::Creator,
        TextField::Caption,
        TextField::Copyright,
        TextField::CopyrightStatus,
        TextField::Headline,
        TextField::JobTitle,
        TextField::Credit,
        TextField::Source,
        TextField::Instructions,
        TextField::UsageTerms,
        TextField::Sublocation,
        TextField::City,
        TextField::State,
        TextField::Country,
        TextField::CountryCode,
    ];

    fn slot(self) -> Slot {
        match self {
            TextField::Title => dublin("title", "Alt", &[]),
            TextField::Creator => dublin("creator", "Seq", &["title"]),
            TextField::Caption => dublin("description", "Alt", &["title", "creator"]),
            TextField::Copyright => dublin(
                "rights",
                "Alt",
                &["title", "creator", "description", "subject"],
            ),
            TextField::UsageTerms => Slot::List(Shape {
                space: Space {
                    uri: RIGHTS,
                    prefix: "xmpRights",
                },
                name: "UsageTerms",
                container: "Alt",
                language: true,
                after: &["title", "creator", "description", "subject", "rights"],
            }),
            TextField::Sublocation => plain(IPTC, "Iptc4xmpCore", "Location"),
            TextField::CountryCode => plain(IPTC, "Iptc4xmpCore", "CountryCode"),
            TextField::CopyrightStatus => plain(RIGHTS, "xmpRights", "Marked"),
            TextField::Headline => photoshop("Headline"),
            TextField::JobTitle => photoshop("AuthorsPosition"),
            TextField::Credit => photoshop("Credit"),
            TextField::Source => photoshop("Source"),
            TextField::Instructions => photoshop("Instructions"),
            TextField::City => photoshop("City"),
            TextField::State => photoshop("State"),
            TextField::Country => photoshop("Country"),
        }
    }
}

/// The default-language value, or the first one written; none when the property is absent.
pub(crate) fn read(source: &str, field: TextField) -> Result<Option<String>, SidecarError> {
    let shape = match field.slot() {
        Slot::List(shape) => shape,
        Slot::Plain(plain) => return plain::read(source, &plain),
    };
    let items = lists::read(source, &shape)?;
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
    let shape = match field.slot() {
        Slot::List(shape) => shape,
        Slot::Plain(plain) => return plain::write(source, &plain, text),
    };
    let values: Vec<String> = Some(text.trim())
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .into_iter()
        .collect();
    lists::write(source, &shape, &values)
}
