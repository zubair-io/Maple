//! The descriptive text rows of the metadata sheet. A row starts
//! with the text every photo shares; one the photos disagree on starts empty and is
//! written only when something is typed.
use gpui::{accesskit::Role, div, prelude::*, px, AnyElement, Context, Entity, Subscription};
use maple_sidecar::TextField as Kind;

use crate::{app::Browser, keywords::Texts, overlays, text_field::TextField, theme};

const LABEL_WIDTH: f32 = 96.0;
/// What `xmpRights:Marked` holds for each choice; unknown leaves it out.
const STATUSES: [(&str, &str); 3] = [
    ("Unknown", ""),
    ("Copyrighted", "True"),
    ("Public domain", "False"),
];

#[derive(Debug, PartialEq, Eq)]
enum Shared {
    Same(String),
    Mixed,
}

enum Entry {
    Typed {
        input: Entity<TextField>,
        _typed: Subscription,
    },
    /// One of a few values; none until one is picked.
    Chosen(Option<&'static str>),
}

struct Row {
    kind: Kind,
    entry: Entry,
    shared: Shared,
}

#[derive(Default)]
pub(super) struct Fields {
    rows: Vec<Row>,
}

fn label(kind: Kind) -> &'static str {
    match kind {
        Kind::Title => "Title",
        Kind::Creator => "Creator",
        Kind::Caption => "Caption",
        Kind::Copyright => "Copyright",
        Kind::CopyrightStatus => "Status",
        Kind::Headline => "Headline",
        Kind::JobTitle => "Job title",
        Kind::Credit => "Credit",
        Kind::Source => "Source",
        Kind::Instructions => "Instructions",
        Kind::UsageTerms => "Usage terms",
        Kind::Sublocation => "Sublocation",
        Kind::City => "City",
        Kind::State => "State",
        Kind::Country => "Country",
        Kind::CountryCode => "Country code",
        Kind::CaptureTime => "Capture time",
        Kind::TimeZone => "Time zone",
        Kind::Latitude => "Latitude",
        Kind::Longitude => "Longitude",
        Kind::Altitude => "Altitude",
    }
}

fn hint(kind: Kind) -> &'static str {
    match kind {
        Kind::CaptureTime => "YYYY-MM-DDThh:mm:ss",
        Kind::TimeZone => "Such as Europe/Paris",
        Kind::Latitude => "Degrees, south is negative",
        Kind::Longitude => "Degrees, west is negative",
        Kind::Altitude => "Metres above sea level",
        _ => "",
    }
}

fn shared<'a>(mut values: impl Iterator<Item = &'a str>) -> Shared {
    let first = values.next().unwrap_or("");
    if values.all(|value| value == first) {
        Shared::Same(first.to_owned())
    } else {
        Shared::Mixed
    }
}

fn change(shared: &Shared, typed: &str) -> Option<String> {
    let typed = typed.trim();
    let changed = match shared {
        Shared::Same(text) => text != typed,
        Shared::Mixed => !typed.is_empty(),
    };
    changed.then(|| typed.to_owned())
}

fn picked(shared: &Shared, chosen: Option<&str>) -> Option<String> {
    chosen
        .filter(|chosen| !matches!(shared, Shared::Same(text) if text == chosen))
        .map(str::to_owned)
}

impl Fields {
    pub(super) fn changes(&self, cx: &gpui::App) -> Vec<(Kind, String)> {
        self.rows
            .iter()
            .filter_map(|row| {
                let changed = match &row.entry {
                    Entry::Typed { input, .. } => change(&row.shared, input.read(cx).text()),
                    Entry::Chosen(chosen) => picked(&row.shared, *chosen),
                };
                Some((row.kind, changed?))
            })
            .collect()
    }

    /// Why what is typed cannot be written; none when all of it can.
    pub(super) fn refusal(&self, cx: &gpui::App) -> Option<&'static str> {
        self.rows.iter().find_map(|row| match &row.entry {
            Entry::Typed { input, .. } => row.kind.refusal(input.read(cx).text()),
            Entry::Chosen(_) => None,
        })
    }

    fn choose(&mut self, kind: Kind, value: &'static str) {
        if let Some(row) = self.rows.iter_mut().find(|row| row.kind == kind) {
            row.entry = Entry::Chosen(Some(value));
        }
    }
}

impl Browser {
    pub(super) fn text_fields(&self, read: &[Texts], cx: &mut Context<Self>) -> Fields {
        let rows = Kind::ALL
            .iter()
            .enumerate()
            .map(|(index, &kind)| {
                let shared = shared(
                    read.iter()
                        .map(|texts| texts.get(index).and_then(Option::as_deref).unwrap_or("")),
                );
                if kind == Kind::CopyrightStatus {
                    return Row {
                        kind,
                        entry: Entry::Chosen(None),
                        shared,
                    };
                }
                let (hint, text) = match &shared {
                    Shared::Same(text) => (hint(kind), text.clone()),
                    Shared::Mixed => ("Mixed", String::new()),
                };
                let input = cx.new(|cx| TextField::new(hint, text, &self.theme, cx));
                let typed = cx.observe(&input, |_, _, cx| cx.notify());
                Row {
                    kind,
                    entry: Entry::Typed {
                        input,
                        _typed: typed,
                    },
                    shared,
                }
            })
            .collect();
        Fields { rows }
    }

    pub(super) fn text_rows(&self, fields: &Fields, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        fields
            .rows
            .iter()
            .map(|row| {
                let kind = row.kind;
                let entry = match &row.entry {
                    Entry::Typed { input, .. } => input.clone().into_any_element(),
                    Entry::Chosen(chosen) => {
                        let current = chosen.or(match &row.shared {
                            Shared::Same(text) => Some(text.as_str()),
                            Shared::Mixed => None,
                        });
                        let chips = STATUSES.into_iter().map(|(name, value)| {
                            let on = current == Some(value);
                            overlays::chip(name, on, theme)
                                .role(Role::RadioButton)
                                .aria_selected(on)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(keywords) = this.grid_menu.keywords.as_mut() {
                                        keywords.texts.choose(kind, value);
                                    }
                                    cx.notify();
                                }))
                        });
                        div()
                            .flex()
                            .gap(px(theme::space(1)))
                            .children(chips)
                            .into_any_element()
                    }
                };
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme::space(2)))
                    .child(
                        div()
                            .w(px(LABEL_WIDTH))
                            .flex_none()
                            .text_size(px(12.0))
                            .text_color(theme.ink_muted)
                            .child(label(row.kind)),
                    )
                    .child(div().flex_1().min_w_0().child(entry))
                    .into_any_element()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photos_that_agree_share_their_text_and_the_rest_are_mixed() {
        assert_eq!(
            shared(["Sea", "Sea"].into_iter()),
            Shared::Same("Sea".into())
        );
        assert_eq!(shared(["", ""].into_iter()), Shared::Same(String::new()));
        assert_eq!(shared(["Sea", ""].into_iter()), Shared::Mixed);
    }

    #[test]
    fn a_picked_status_is_written_unless_every_photo_already_has_it() {
        let marked = Shared::Same("True".into());
        assert_eq!(picked(&marked, None), None);
        assert_eq!(picked(&marked, Some("True")), None);
        assert_eq!(picked(&marked, Some("")), Some(String::new()));
        assert_eq!(picked(&Shared::Mixed, Some("")), Some(String::new()));
        assert_eq!(picked(&Shared::Mixed, Some("False")), Some("False".into()));
    }

    #[test]
    fn only_a_row_that_was_really_edited_is_written() {
        let same = Shared::Same("Sea".into());
        assert_eq!(change(&same, " Sea "), None);
        assert_eq!(change(&same, ""), Some(String::new()));
        assert_eq!(change(&same, "Shore"), Some("Shore".into()));
        assert_eq!(change(&Shared::Mixed, " "), None);
        assert_eq!(change(&Shared::Mixed, "Shore"), Some("Shore".into()));
    }
}
