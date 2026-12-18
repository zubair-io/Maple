//! The descriptive text every Maple app edits: the Dublin Core lists, the usage terms
//! and the IPTC attributes.
use super::gps::{self, Axis};
use super::lists::{self, Shape, Space, DUBLIN_CORE};
use super::plain::{self, Plain};
use super::PAPP;
use crate::SidecarError;

const PHOTOSHOP: &str = "http://ns.adobe.com/photoshop/1.0/";
const IPTC: &str = "http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/";
const RIGHTS: &str = "http://ns.adobe.com/xap/1.0/rights/";
const EXIF: &str = "http://ns.adobe.com/exif/1.0/";
const ALTITUDE_LIMIT: f64 = 100_000.0;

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
    /// When the photo was taken, as the ISO 8601 text every Maple app writes.
    CaptureTime,
    /// The IANA name of the zone the capture time is in.
    TimeZone,
    /// Signed decimal degrees; south is negative.
    Latitude,
    /// Signed decimal degrees; west is negative.
    Longitude,
    /// Metres above sea level; below is negative.
    Altitude,
}

enum Slot {
    List(Shape),
    Plain(Plain),
    Coordinate(Plain, Axis),
    Altitude,
}

const ALTITUDE: Plain = exif("GPSAltitude");
const ALTITUDE_REFERENCE: Plain = exif("GPSAltitudeRef");

const fn exif(name: &'static str) -> Plain {
    Plain {
        space: Space {
            uri: EXIF,
            prefix: "exif",
        },
        name,
    }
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
    pub const ALL: [TextField; 21] = [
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
        TextField::CaptureTime,
        TextField::TimeZone,
        TextField::Latitude,
        TextField::Longitude,
        TextField::Altitude,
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
            TextField::CaptureTime => Slot::Plain(exif("DateTimeOriginal")),
            TextField::TimeZone => plain(PAPP, "papp", "TimeZone"),
            TextField::Latitude => Slot::Coordinate(exif("GPSLatitude"), Axis::Latitude),
            TextField::Longitude => Slot::Coordinate(exif("GPSLongitude"), Axis::Longitude),
            TextField::Altitude => Slot::Altitude,
        }
    }

    /// The number `text` gives for a position field; why not, when it gives none.
    /// Blank text and the other fields are never refused.
    pub fn refusal(self, text: &str) -> Option<&'static str> {
        let (limit, refusal) = match self {
            TextField::Latitude => (
                Axis::Latitude.limit(),
                "Latitude is a number from -90 to 90.",
            ),
            TextField::Longitude => (
                Axis::Longitude.limit(),
                "Longitude is a number from -180 to 180.",
            ),
            TextField::Altitude => (ALTITUDE_LIMIT, "Altitude is a number of metres."),
            _ => return None,
        };
        let text = text.trim();
        let number = text.parse::<f64>().ok().filter(|it| it.abs() <= limit);
        (!text.is_empty() && number.is_none()).then_some(refusal)
    }
}

fn number(field: TextField, text: &str) -> Result<Option<f64>, SidecarError> {
    match field.refusal(text) {
        Some(refusal) => Err(SidecarError::Invalid(refusal.into())),
        None => Ok(text.trim().parse::<f64>().ok()),
    }
}

/// The default-language value, or the first one written; none when the property is absent.
pub(crate) fn read(source: &str, field: TextField) -> Result<Option<String>, SidecarError> {
    let shape = match field.slot() {
        Slot::List(shape) => shape,
        Slot::Plain(plain) => return plain::read(source, &plain),
        Slot::Coordinate(plain, axis) => {
            return Ok(plain::read(source, &plain)?
                .and_then(|text| gps::decoded(&text, axis))
                .map(|degrees| gps::shown(degrees, 6)))
        }
        Slot::Altitude => {
            let reference = plain::read(source, &ALTITUDE_REFERENCE)?;
            return Ok(plain::read(source, &ALTITUDE)?
                .and_then(|value| gps::decoded_altitude(&value, reference.as_deref()))
                .map(|metres| gps::shown(metres, 3)));
        }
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
        Slot::Coordinate(plain, axis) => {
            let spelled = number(field, text)?.map(|degrees| gps::encoded(degrees, axis));
            return plain::write(source, &plain, spelled.as_deref().unwrap_or(""));
        }
        Slot::Altitude => {
            let spelled = number(field, text)?.map(gps::encoded_altitude);
            let (value, reference) = spelled
                .as_ref()
                .map_or(("", ""), |(value, reference)| (value.as_str(), *reference));
            let valued = plain::write(source, &ALTITUDE, value)?;
            return plain::write(&valued, &ALTITUDE_REFERENCE, reference);
        }
    };
    let values: Vec<String> = Some(text.trim())
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .into_iter()
        .collect();
    lists::write(source, &shape, &values)
}
