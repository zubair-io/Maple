//! The descriptive text rows of the metadata sheet. A row starts
//! with the text every photo shares; one the photos disagree on starts empty and is
//! written only when something is typed.
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, Subscription};
use maple_sidecar::TextField as Kind;

use crate::{app::Browser, keywords::Texts, text_field::TextField, theme};

const LABEL_WIDTH: f32 = 96.0;

#[derive(Debug, PartialEq, Eq)]
enum Shared {
    Same(String),
    Mixed,
}

struct Row {
    kind: Kind,
    input: Entity<TextField>,
    shared: Shared,
    _typed: Subscription,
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

impl Fields {
    pub(super) fn changes(&self, cx: &gpui::App) -> Vec<(Kind, String)> {
        self.rows
            .iter()
            .filter_map(|row| Some((row.kind, change(&row.shared, row.input.read(cx).text())?)))
            .collect()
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
                let (hint, text) = match &shared {
                    Shared::Same(text) => ("", text.clone()),
                    Shared::Mixed => ("Mixed", String::new()),
                };
                let input = cx.new(|cx| TextField::new(hint, text, &self.theme, cx));
                let typed = cx.observe(&input, |_, _, cx| cx.notify());
                Row {
                    kind,
                    input,
                    shared,
                    _typed: typed,
                }
            })
            .collect();
        Fields { rows }
    }

    pub(super) fn text_rows(&self, fields: &Fields) -> Vec<AnyElement> {
        let theme = &self.theme;
        fields
            .rows
            .iter()
            .map(|row| {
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
                    .child(div().flex_1().min_w_0().child(row.input.clone()))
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
    fn only_a_row_that_was_really_edited_is_written() {
        let same = Shared::Same("Sea".into());
        assert_eq!(change(&same, " Sea "), None);
        assert_eq!(change(&same, ""), Some(String::new()));
        assert_eq!(change(&same, "Shore"), Some("Shore".into()));
        assert_eq!(change(&Shared::Mixed, " "), None);
        assert_eq!(change(&Shared::Mixed, "Shore"), Some("Shore".into()));
    }
}
