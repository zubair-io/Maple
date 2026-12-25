//! The Film group: the film look picker, as a row of category
//! tabs over that category's looks, with None to take the look off. Picking is one undo
//! step; the Strength slider below it only shows while a look is on.
use gpui::{
    accesskit::{Action, Role},
    div,
    prelude::*,
    px, AnyElement, Context, FontWeight, SharedString,
};
use raw_core::{
    film_catalog::{FilmCategory, FilmLookEntry, FILM_CATALOG},
    types::adjustment::AdjustmentModel,
};

use super::{panel::slider_inset, Editor};
use crate::{app::Browser, theme::space};

pub(super) const CATEGORIES: [(FilmCategory, &str); 6] = [
    (FilmCategory::ColorNegative, "Color negative"),
    (FilmCategory::Slide, "Slide"),
    (FilmCategory::BlackWhite, "Black & white"),
    (FilmCategory::CinemaPrint, "Cinema print"),
    (FilmCategory::ConsumerVintage, "Consumer & vintage"),
    (FilmCategory::Instant, "Instant"),
];

const LABEL_SIZE: f32 = 12.0;
const ROW_HEIGHT: f32 = 28.0;

fn entry(id: &str) -> Option<&'static FilmLookEntry> {
    FILM_CATALOG.iter().find(|entry| entry.id == id)
}

/// What the panel says is applied: a look this build's catalog lacks still renders as
/// identity and stays in the sidecar, so it is named as unavailable rather than None.
pub(super) fn applied_name(id: &str) -> &'static str {
    match (id.is_empty(), entry(id)) {
        (true, _) => "None",
        (false, Some(entry)) => entry.name,
        (false, None) => "Unavailable look",
    }
}

/// The tab the picker opens on: the applied look's category, else colour negative.
pub(super) fn shown_category(chosen: Option<FilmCategory>, id: &str) -> FilmCategory {
    chosen
        .or_else(|| entry(id).map(|entry| entry.category))
        .unwrap_or(FilmCategory::ColorNegative)
}

impl Editor {
    pub fn film_look(&self) -> Option<&str> {
        self.session()
            .map(|session| session.document.model.film_look.as_str())
    }

    /// One undo step, like any other choice in the panel. An empty id takes the look off.
    pub fn set_film_look(&mut self, id: &str) {
        let model = self.session().map(|session| AdjustmentModel {
            film_look: id.to_owned(),
            ..session.document.model.clone()
        });
        if let Some(model) = model {
            self.replace_model(model);
        }
    }
}

impl Browser {
    fn pick_film_look(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.as_mut() {
            editor.set_film_look(id);
            cx.notify();
        }
    }

    pub(super) fn film_section(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editor = self.editor.as_ref()?;
        let applied = editor.film_look()?.to_owned();
        let category = shown_category(editor.film_category, &applied);
        let theme = &self.theme;
        let tabs = CATEGORIES.map(|(each, label)| {
            let selected = each == category;
            div()
                .id(SharedString::from(format!("editor-film-category-{label}")))
                .role(Role::Tab)
                .aria_label(label)
                .aria_selected(selected)
                .px(px(space(1)))
                .py(px(4.0))
                .rounded(px(crate::theme::radius("control")))
                .text_size(px(LABEL_SIZE))
                .cursor_pointer()
                .when(selected, |tab| {
                    tab.bg(theme.raised)
                        .text_color(theme.ink)
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .when(!selected, |tab| tab.text_color(theme.ink_muted))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(editor) = this.editor.as_mut() {
                        editor.film_category = Some(each);
                        cx.notify();
                    }
                }))
        });
        let none = std::iter::once(("", "None"));
        let looks = FILM_CATALOG
            .iter()
            .filter(|entry| entry.category == category)
            .map(|entry| (entry.id, entry.name));
        let count = FILM_CATALOG
            .iter()
            .filter(|entry| entry.category == category)
            .count()
            + 1;
        let rows = none.chain(looks).enumerate().map(|(position, (id, name))| {
            let selected = id == applied;
            let browser = cx.entity().downgrade();
            div()
                .id(SharedString::from(format!(
                    "editor-film-look-{}",
                    id_or_none(id)
                )))
                .role(Role::ListBoxOption)
                .aria_label(name)
                .aria_selected(selected)
                .aria_position_in_set(position + 1)
                .aria_size_of_set(count)
                .min_h(px(ROW_HEIGHT))
                .px(px(space(1)))
                .flex()
                .items_center()
                .rounded(px(crate::theme::radius("control")))
                .text_size(px(LABEL_SIZE))
                .cursor_pointer()
                .when(selected, |row| {
                    row.bg(theme.active.opacity(0.18))
                        .text_color(theme.ink)
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .when(!selected, |row| row.text_color(theme.ink_muted))
                .child(name)
                // A screen reader's click is otherwise a press at the row's place on
                // screen, which misses a row scrolled out of the panel.
                .on_a11y_action(Action::Click, move |_, _, cx| {
                    let _ = browser.update(cx, |this, cx| this.pick_film_look(id, cx));
                })
                .on_click(cx.listener(move |this, _, _, cx| this.pick_film_look(id, cx)))
        });
        Some(
            div()
                .id("editor-film")
                .px(px(slider_inset()))
                .pb(px(space(1)))
                .flex()
                .flex_col()
                .gap(px(space(0)))
                .child(
                    div()
                        .id("editor-film-applied")
                        .role(Role::Status)
                        .aria_label(format!("Film look: {}", applied_name(&applied)))
                        .flex()
                        .justify_between()
                        .text_size(px(LABEL_SIZE))
                        .child(div().text_color(theme.ink_muted).child("Look"))
                        .child(div().text_color(theme.ink).child(applied_name(&applied))),
                )
                .child(
                    div()
                        .id("editor-film-categories")
                        .role(Role::TabList)
                        .aria_label("Film categories")
                        .flex()
                        .flex_wrap()
                        .gap(px(4.0))
                        .children(tabs),
                )
                .child(
                    div()
                        .id("editor-film-looks")
                        .role(Role::ListBox)
                        .aria_label("Film looks")
                        .flex()
                        .flex_col()
                        .children(rows),
                )
                .into_any_element(),
        )
    }
}

fn id_or_none(id: &str) -> &str {
    if id.is_empty() {
        "none"
    } else {
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_catalog_category_has_a_tab() {
        for entry in FILM_CATALOG {
            assert!(
                CATEGORIES
                    .iter()
                    .any(|(category, _)| *category == entry.category),
                "{} has no tab",
                entry.id
            );
        }
    }

    #[test]
    fn the_picker_names_none_known_and_unknown_looks() {
        let known = FILM_CATALOG[0];
        assert_eq!(applied_name(""), "None");
        assert_eq!(applied_name(known.id), known.name);
        assert_eq!(
            applied_name("look-from-a-newer-catalog"),
            "Unavailable look"
        );
    }

    #[test]
    fn the_picker_opens_on_the_applied_looks_category_until_a_tab_is_chosen() {
        let slide = FILM_CATALOG
            .iter()
            .find(|entry| entry.category == FilmCategory::Slide)
            .unwrap();
        assert_eq!(shown_category(None, slide.id), FilmCategory::Slide);
        assert_eq!(shown_category(None, ""), FilmCategory::ColorNegative);
        assert_eq!(
            shown_category(Some(FilmCategory::Instant), slide.id),
            FilmCategory::Instant
        );
    }
}
