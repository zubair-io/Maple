//! The browse query grammar (#6699): one text string is the whole filter
//! state of a folder. Chips write `key:value` tokens into it and typing a
//! token lights its chip; anything else is free text. Every host parses and
//! matches through this module so a query means the same on each of them.
//!
//! Tokens: `rating:3` (three stars and up), `rating:none`, `flag:pick`,
//! `flag:reject`, `flag:none`, `label:green` (`color:` is an alias),
//! `label:none`, `kind:raw` (a RAW, with or without a JPEG), `kind:pair`,
//! `kind:heic`, `kind:jpeg`, `edited:yes`, `edited:no`, and `camera:x-t5`
//! (the camera's whole model name, any case). A value with spaces is quoted:
//! `camera:"X-T5"`. An unknown key, or a key with no value, is free text.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Facet {
    Rating,
    Flag,
    Label,
    Kind,
    Edited,
    Camera,
}

impl Facet {
    pub const ALL: [Facet; 6] = [
        Facet::Rating,
        Facet::Flag,
        Facet::Label,
        Facet::Kind,
        Facet::Edited,
        Facet::Camera,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Facet::Rating => "rating",
            Facet::Flag => "flag",
            Facet::Label => "label",
            Facet::Kind => "kind",
            Facet::Edited => "edited",
            Facet::Camera => "camera",
        }
    }

    pub fn from_key(key: &str) -> Option<Facet> {
        let lower = key.to_ascii_lowercase();
        let canonical = if lower == "color" {
            "label"
        } else {
            lower.as_str()
        };
        Facet::ALL.into_iter().find(|f| f.key() == canonical)
    }

    /// The values the facet's menu offers, in menu order. Camera's come from
    /// the photos themselves, so it has none here.
    pub fn fixed_values(self) -> &'static [&'static str] {
        match self {
            Facet::Rating => &["none", "1", "3", "4", "5"],
            Facet::Flag => &["pick", "none", "reject"],
            Facet::Label => &["red", "orange", "yellow", "green", "blue", "purple"],
            Facet::Kind => &["raw", "pair", "heic", "jpeg"],
            Facet::Edited => &["yes", "no"],
            Facet::Camera => &[],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flag {
    None,
    Pick,
    Reject,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A RAW file on its own.
    Raw,
    /// A RAW file with a JPEG of the same name.
    Pair,
    Heic,
    Jpeg,
    Other,
}

/// What the matcher knows about one photo. Text fields may be empty.
#[derive(Clone, Debug, PartialEq)]
pub struct PhotoFacts {
    pub name: String,
    pub stars: u8,
    pub flag: Flag,
    /// A colour label's lowercase name, such as `green`.
    pub label: Option<String>,
    pub kind: Kind,
    pub edited: bool,
    pub camera: String,
    pub folder: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    /// Lowercase words that must each appear in a photo's name, camera or
    /// folder.
    pub text: Vec<String>,
    /// The set facets, lowercase, last token winning.
    pub facets: Vec<(Facet, String)>,
    /// The same facets as the query spells them, for showing.
    pub written: Vec<(Facet, String)>,
}

impl Query {
    pub fn value(&self, facet: Facet) -> Option<&str> {
        self.facets
            .iter()
            .find(|(f, _)| *f == facet)
            .map(|(_, v)| v.as_str())
    }
}

/// One token of the query string, as written.
#[derive(Debug, PartialEq, Eq)]
struct Token<'a> {
    raw: &'a str,
    key: Option<&'a str>,
    value: &'a str,
}

fn tokens(input: &str) -> Vec<Token<'_>> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(offset) = input[at..].find(|c: char| !c.is_whitespace()) {
        let start = at + offset;
        let end = token_end(input, start);
        let raw = &input[start..end];
        let word_len = key_len(raw);
        let keyed = word_len > 0 && raw[word_len..].starts_with(':');
        let (key, value) = if keyed {
            (
                Some(&raw[..word_len]),
                raw[word_len + 1..].trim_matches('"'),
            )
        } else {
            (None, raw.trim_matches('"'))
        };
        found.push(Token { raw, key, value });
        at = end;
    }
    found
}

fn key_len(text: &str) -> usize {
    text.bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
        .count()
}

/// A token ends at the next space, or after its closing quote when it opens
/// one (`"two words"`, `camera:"X T5"`); an unclosed quote runs to the space.
fn token_end(input: &str, start: usize) -> usize {
    let rest = &input[start..];
    let word_len = key_len(rest);
    let quote_at = if rest.starts_with('"') {
        Some(0)
    } else if word_len > 0 && rest[word_len..].starts_with(":\"") {
        Some(word_len + 1)
    } else {
        None
    };
    let quoted_end = quote_at.and_then(|q| rest[q + 1..].find('"').map(|i| q + 1 + i + 1));
    let space_end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    start + quoted_end.unwrap_or(space_end)
}

pub fn parse(input: &str) -> Query {
    tokens(input)
        .into_iter()
        .fold(Query::default(), |mut query, token| {
            let facet = token.key.and_then(Facet::from_key);
            match facet {
                Some(f) if !token.value.is_empty() => {
                    query.facets.retain(|(g, _)| *g != f);
                    query.facets.push((f, token.value.to_lowercase()));
                    query.written.retain(|(g, _)| *g != f);
                    query.written.push((f, token.value.to_string()));
                }
                _ if !token.value.is_empty() || token.key.is_some() => {
                    query.text.push(
                        if token.key.is_some() {
                            token.raw
                        } else {
                            token.value
                        }
                        .to_lowercase(),
                    );
                }
                _ => {}
            }
            query
        })
}

/// The query string with `facet` set to `value`, or cleared when `value` is
/// `None`. Other tokens keep their order and spelling.
pub fn with_facet(input: &str, facet: Facet, value: Option<&str>) -> String {
    let kept = tokens(input)
        .into_iter()
        .filter(|t| t.key.and_then(Facet::from_key) != Some(facet))
        .map(|t| t.raw.to_string());
    let unquoted = value.map(|v| v.replace('"', ""));
    let added = unquoted.as_deref().filter(|v| !v.is_empty()).map(|v| {
        if v.contains(char::is_whitespace) {
            format!("{}:\"{v}\"", facet.key())
        } else {
            format!("{}:{v}", facet.key())
        }
    });
    kept.chain(added).collect::<Vec<_>>().join(" ")
}

/// A photo ready for matching: its text lowercased once per run.
pub struct Prepared<'a> {
    photo: &'a PhotoFacts,
    text: String,
    camera: String,
}

pub fn prepare(photos: &[PhotoFacts]) -> Vec<Prepared<'_>> {
    photos
        .iter()
        .map(|photo| Prepared {
            photo,
            text: [
                photo.name.as_str(),
                photo.camera.as_str(),
                photo.folder.as_str(),
            ]
            .join(" ")
            .to_lowercase(),
            camera: photo.camera.to_lowercase(),
        })
        .collect()
}

fn facet_matches(facet: Facet, value: &str, prepared: &Prepared) -> bool {
    let photo = prepared.photo;
    match facet {
        Facet::Rating => match value {
            "none" => photo.stars == 0,
            v => v
                .trim_start_matches(">=")
                .parse::<u8>()
                .is_ok_and(|n| photo.stars >= n),
        },
        Facet::Flag => match value {
            "pick" | "picks" => photo.flag == Flag::Pick,
            "reject" | "rejected" => photo.flag == Flag::Reject,
            "none" | "unflagged" => photo.flag == Flag::None,
            _ => false,
        },
        Facet::Label => match value {
            "none" => photo.label.is_none(),
            v => photo
                .label
                .as_deref()
                .is_some_and(|l| l.eq_ignore_ascii_case(v)),
        },
        Facet::Kind => match value {
            "raw" => matches!(photo.kind, Kind::Raw | Kind::Pair),
            "pair" => photo.kind == Kind::Pair,
            "heic" => photo.kind == Kind::Heic,
            "jpeg" | "jpg" => photo.kind == Kind::Jpeg,
            _ => false,
        },
        Facet::Edited => match value {
            "yes" | "true" => photo.edited,
            "no" | "false" => !photo.edited,
            _ => false,
        },
        Facet::Camera => prepared.camera == value,
    }
}

/// Whether the photo matches every set facet but `skip`, and every word.
pub fn matches(query: &Query, prepared: &Prepared, skip: Option<Facet>) -> bool {
    query
        .facets
        .iter()
        .filter(|(f, _)| Some(*f) != skip)
        .all(|(f, v)| facet_matches(*f, v, prepared))
        && query
            .text
            .iter()
            .all(|word| prepared.text.contains(word.as_str()))
}

/// For a facet's menu: `any` with how many photos match the rest of the
/// query, then each value the facet offers and how many photos would match
/// with that value in place of the facet's current one. Camera offers the
/// cameras of the photos that match the rest of the query, most photos first.
pub fn facet_counts(query: &Query, prepared: &[Prepared], facet: Facet) -> Vec<(String, usize)> {
    let rest: Vec<&Prepared> = prepared
        .iter()
        .filter(|p| matches(query, p, Some(facet)))
        .collect();
    let values: Vec<(String, usize)> = if facet == Facet::Camera {
        let by_camera = rest
            .iter()
            .map(|p| p.photo.camera.as_str())
            .filter(|c| !c.is_empty())
            .fold(std::collections::BTreeMap::new(), |mut counts, camera| {
                *counts.entry(camera).or_insert(0usize) += 1;
                counts
            });
        sorted_by_count(
            by_camera
                .into_iter()
                .map(|(camera, n)| (camera.to_string(), n))
                .collect(),
        )
    } else {
        facet
            .fixed_values()
            .iter()
            .map(|v| {
                let n = rest.iter().filter(|p| facet_matches(facet, v, p)).count();
                (v.to_string(), n)
            })
            .collect()
    };
    std::iter::once(("any".to_string(), rest.len()))
        .chain(values)
        .collect()
}

fn sorted_by_count(counted: Vec<(String, usize)>) -> Vec<(String, usize)> {
    let mut sorted = counted;
    sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    sorted
}
