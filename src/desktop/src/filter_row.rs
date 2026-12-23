//! Filtering in the Transit 5.4 folder head: the query field sits on the title's line, and
//! while it is in use the row under the head offers the scope and one chip a facet. A chip
//! opens the facet's values with how many photos each would show; a set facet is an
//! outlined pill that clears with its cross. Chips write tokens into the field's text.
use gpui::{
    accesskit::Role, anchored, deferred, div, point, prelude::*, px, Anchor, AnchoredPositionMode,
    AnyElement, Context, FontWeight, SharedString, Window,
};
use maple_browse::query::{self, Facet};

use crate::{
    app::{Browser, Mode},
    chrome::eyebrow,
    commands,
    icons::icon,
    text_field::TextField,
    theme,
    title_row::MARGIN,
};

const FIELD_WIDTH: f32 = 204.0;
const CHIP_HEIGHT: f32 = 32.0;
const MENU_WIDTH: f32 = 240.0;
const GLYPH: f32 = 16.0;

fn name(facet: Facet) -> &'static str {
    match facet {
        Facet::Rating => "Rating",
        Facet::Flag => "Flag",
        Facet::Label => "Label",
        Facet::Kind => "Kind",
        Facet::Edited => "Edits",
        Facet::Camera => "Camera",
    }
}

fn any(facet: Facet) -> &'static str {
    match facet {
        Facet::Rating => "Any rating",
        Facet::Flag => "Any flag",
        Facet::Label => "Any label",
        Facet::Kind => "Any kind",
        Facet::Edited => "Edited or not",
        Facet::Camera => "Any camera",
    }
}

fn capitalised(word: &str) -> String {
    let mut letters = word.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

/// A value as its menu row words it.
fn row_label(facet: Facet, value: &str) -> String {
    match (facet, value) {
        (Facet::Rating, "none") => "No rating".to_owned(),
        (Facet::Rating, "1") => "1 star and up".to_owned(),
        (Facet::Rating, "5") => "5 stars".to_owned(),
        (Facet::Rating, stars) => format!("{stars} stars and up"),
        _ => pill_label(facet, value),
    }
}

/// A value as the set chip words it, after the facet's name.
fn pill_label(facet: Facet, value: &str) -> String {
    match (facet, value) {
        (Facet::Rating, "none") => "None".to_owned(),
        (Facet::Rating, "5") => "5".to_owned(),
        (Facet::Rating, stars) => format!("{stars}+"),
        (Facet::Flag, "pick" | "picks") => "Picks".to_owned(),
        (Facet::Flag, "reject" | "rejected") => "Rejected".to_owned(),
        (Facet::Flag, "none" | "unflagged") => "Unflagged".to_owned(),
        (Facet::Label, "none") => "None".to_owned(),
        (Facet::Kind, "raw") => "RAW".to_owned(),
        (Facet::Kind, "pair") => "RAW + JPEG".to_owned(),
        (Facet::Kind, "heic") => "HEIC".to_owned(),
        (Facet::Kind, "jpeg" | "jpg") => "JPEG".to_owned(),
        (Facet::Edited, "yes" | "true") => "Edited".to_owned(),
        (Facet::Edited, "no" | "false") => "Not edited".to_owned(),
        (Facet::Camera, camera) => camera.to_owned(),
        (_, word) => capitalised(word),
    }
}

impl Browser {
    fn placeholder(&self) -> String {
        "Filter".to_owned()
    }

    fn query_field(
        &mut self,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Entity<TextField> {
        let label = self.placeholder();
        let field = cx.new(|cx| {
            let mut field = TextField::new(label, text, &self.theme, cx).filled(self.theme.raised);
            field.append("", cx);
            field
        });
        let handle = field.read(cx).focus_handle();
        let arranging = &mut self.grid_menu.arranging;
        arranging.watching = vec![
            cx.observe(&field, |this, field, cx| {
                let input = field.read(cx).text().to_owned();
                if input != this.grid_menu.arranging.input {
                    this.set_query(input, cx);
                }
                cx.notify();
            }),
            cx.on_focus(&handle, window, |_, _, cx| cx.notify()),
            cx.on_blur(&handle, window, |_, _, cx| cx.notify()),
        ];
        arranging.field = Some(field.clone());
        field
    }

    /// Puts the caret in the filter field, making the field on first use.
    pub(crate) fn begin_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode != Mode::Browse || self.grid_menu.asking() {
            return;
        }
        let field = match self.grid_menu.arranging.field.clone() {
            Some(field) => field,
            None => self.query_field(String::new(), window, cx),
        };
        field.update(cx, |field, cx| field.focus(window, cx));
        cx.notify();
    }

    pub(crate) fn searching(&self, window: &Window, cx: &gpui::App) -> bool {
        self.grid_menu
            .arranging
            .field
            .as_ref()
            .is_some_and(|field| field.read(cx).focus_handle().is_focused(window))
    }

    /// Escape in the field: clears the query and gives the keys back to the grid.
    pub(crate) fn stop_search(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let arranging = &mut self.grid_menu.arranging;
        let menu_open = arranging.facet_menu.take().is_some() || arranging.scope_open;
        arranging.scope_open = false;
        if menu_open {
            cx.notify();
            return true;
        }
        if !self.searching(window, cx) {
            return false;
        }
        self.clear_query(window, cx);
        true
    }

    pub(crate) fn clear_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let arranging = &mut self.grid_menu.arranging;
        arranging.field = None;
        arranging.watching.clear();
        window.focus(&self.focus, cx);
        self.set_query(String::new(), cx);
    }

    /// Writes the facet's token into the query, or takes it out for `None`.
    fn set_facet(
        &mut self,
        facet: Facet,
        value: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = query::with_facet(&self.grid_menu.arranging.input, facet, value);
        self.grid_menu.arranging.facet_menu = None;
        self.query_field(input.clone(), window, cx);
        self.set_query(input, cx);
    }

    /// The field on the head's line: a search button until first used, then the field.
    pub(crate) fn filter_field(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let arranging = &self.grid_menu.arranging;
        let callout = f32::from(theme::type_role("callout").size);
        let clear = arranging.filtering().then(|| {
            div()
                .id("filter-clear")
                .role(Role::Button)
                .aria_label("Clear the filter")
                .absolute()
                .right(px(theme::space(1)))
                .top(px((CHIP_HEIGHT - GLYPH) / 2.0))
                .cursor_pointer()
                .occlude()
                .on_click(cx.listener(|this, _, window, cx| this.clear_query(window, cx)))
                .child(icon("close", GLYPH, theme.ink_muted))
        });
        let field = match arranging.field.clone() {
            Some(field) => div()
                .relative()
                .occlude()
                .w(px(FIELD_WIDTH))
                .flex_none()
                .child(field)
                .children(clear)
                .into_any_element(),
            None => div()
                .id("filter-field")
                .role(Role::Button)
                .aria_label(self.placeholder())
                .w(px(FIELD_WIDTH))
                .flex_none()
                .h(px(CHIP_HEIGHT))
                .px(px(theme::space(2)))
                .flex()
                .items_center()
                .gap(px(theme::space(1)))
                .rounded(px(theme::radius("control")))
                .bg(theme.raised)
                .text_size(px(callout))
                .text_color(theme.ink_muted)
                .cursor_text()
                // A window drag area underneath takes the press on Windows unless hidden.
                .occlude()
                .on_click(cx.listener(|this, _, window, cx| this.begin_search(window, cx)))
                .child(icon("search", GLYPH, theme.ink_muted))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(self.placeholder()),
                )
                .child(commands::Key::Primary("F").shown())
                .into_any_element(),
        };
        field
    }

    /// The scope and the facet chips, under the head while the filter is in use.
    pub(crate) fn filter_row(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let arranging = &self.grid_menu.arranging;
        let in_use = self.searching(window, cx)
            || arranging.filtering()
            || arranging.facet_menu.is_some()
            || arranging.scope_open
            || arranging.scope != crate::scope::Scope::Folder;
        if !in_use {
            return None;
        }
        let callout = f32::from(theme::type_role("callout").size);
        let row = div()
            .id("filter-row")
            .role(Role::Toolbar)
            .aria_label("Filter photos")
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap(px(theme::space(0)))
            .px(px(MARGIN))
            .pt(px(theme::space(1)))
            .pb(px(theme::space(2)))
            .text_size(px(callout))
            .child(self.scope_chip(cx))
            .children(Facet::ALL.map(|facet| self.facet_chip(facet, cx)));
        Some(row.into_any_element())
    }

    fn facet_chip(&self, facet: Facet, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let arranging = &self.grid_menu.arranging;
        let open = arranging.facet_menu == Some(facet);
        let set = arranging.written(facet).map(|written| match facet {
            Facet::Camera => written.to_owned(),
            _ => pill_label(facet, &written.to_lowercase()),
        });
        let spoken = match &set {
            Some(value) => format!("{}: {value}", name(facet)),
            None => name(facet).to_owned(),
        };
        let toggle = cx.listener(move |this, _, _, cx| {
            let menu = &mut this.grid_menu.arranging.facet_menu;
            *menu = (*menu != Some(facet)).then_some(facet);
            cx.notify();
        });
        let chip = div()
            .id(name(facet))
            .role(Role::Button)
            .aria_label(spoken)
            .aria_expanded(open)
            .h(px(CHIP_HEIGHT))
            .px(px(theme::space(2)))
            .flex()
            .items_center()
            .gap(px(theme::space(0)))
            .rounded_full()
            .cursor_pointer()
            .hover(|chip| chip.bg(theme.raised))
            .on_click(toggle);
        let chip = match set {
            Some(value) => chip
                .border_1()
                .border_color(theme.marker)
                .bg(theme.marker.opacity(0.14))
                .child(
                    div()
                        .text_color(theme.ink_muted)
                        .child(format!("{}:", name(facet))),
                )
                .child(
                    div()
                        .ml(px(theme::space(0)))
                        .font_weight(FontWeight::BOLD)
                        .child(value),
                )
                .child(
                    div()
                        .id("clear")
                        .role(Role::Button)
                        .aria_label(format!("Clear {}", name(facet)))
                        .ml(px(theme::space(1)))
                        .cursor_pointer()
                        .occlude()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.set_facet(facet, None, window, cx)
                        }))
                        .child(icon("close", 14.0, theme.ink_muted)),
                ),
            None => chip
                .text_color(theme.ink_muted)
                .child(name(facet))
                .child(icon("expand_more", GLYPH, theme.ink_muted)),
        };
        div()
            .flex_none()
            .child(chip)
            .when(open, |anchor| {
                anchor.child(deferred(
                    anchored()
                        .position_mode(AnchoredPositionMode::Local)
                        .anchor(Anchor::TopLeft)
                        .position(point(px(0.0), px(CHIP_HEIGHT + theme::space(0))))
                        .snap_to_window()
                        .child(self.facet_menu(facet, cx)),
                ))
            })
            .into_any_element()
    }

    fn facet_menu(&self, facet: Facet, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let arranging = &self.grid_menu.arranging;
        let current = arranging.query.value(facet).map(str::to_owned);
        let line = theme.line;
        let rows =
            arranging
                .counts(facet)
                .into_iter()
                .enumerate()
                .map(|(position, (value, count))| {
                    let is_any = position == 0;
                    let label: SharedString = if is_any {
                        any(facet).into()
                    } else {
                        row_label(facet, &value).into()
                    };
                    let chosen = if is_any {
                        current.is_none()
                    } else {
                        current.as_deref() == Some(value.to_lowercase().as_str())
                    };
                    div()
                        .id(label.clone())
                        .role(Role::MenuItemRadio)
                        .aria_label(format!("{label}, {count}"))
                        .aria_selected(chosen)
                        .flex()
                        .items_center()
                        .gap(px(theme::space(1)))
                        .px(px(theme::space(2)))
                        .py(px(theme::space(1)))
                        .rounded(px(theme::radius("control")))
                        .hover(move |row| row.bg(line))
                        .cursor_pointer()
                        .when(chosen, |row| row.font_weight(FontWeight::BOLD))
                        .child(div().flex_1().child(label))
                        .child(div().text_color(theme.ink_muted).child(count.to_string()))
                        .child(
                            div()
                                .size(px(6.0))
                                .rounded_full()
                                .when(chosen, |dot| dot.bg(theme.marker)),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let value = (!is_any).then_some(value.as_str());
                            this.set_facet(facet, value, window, cx);
                        }))
                });
        div()
            .id("facet-menu")
            .role(Role::Menu)
            .aria_label(name(facet))
            .w(px(MENU_WIDTH))
            .max_h(px(420.0))
            .overflow_y_scroll()
            .p(px(theme::space(1)))
            .bg(theme.raised)
            .border_1()
            .border_color(theme.line)
            .rounded(px(theme::radius("panel")))
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.grid_menu.arranging.facet_menu = None;
                cx.notify();
            }))
            .child(
                div()
                    .px(px(theme::space(2)))
                    .py(px(theme::space(1)))
                    .text_size(px(f32::from(theme::type_role("caps").size)))
                    .font_weight(FontWeight::BLACK)
                    .text_color(theme.ink_muted)
                    .child(eyebrow(name(facet))),
            )
            .children(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_value_reads_as_the_design_words_it() {
        assert_eq!(row_label(Facet::Rating, "3"), "3 stars and up");
        assert_eq!(row_label(Facet::Rating, "1"), "1 star and up");
        assert_eq!(row_label(Facet::Rating, "5"), "5 stars");
        assert_eq!(row_label(Facet::Rating, "none"), "No rating");
        assert_eq!(pill_label(Facet::Rating, "3"), "3+");
        assert_eq!(pill_label(Facet::Flag, "pick"), "Picks");
        assert_eq!(pill_label(Facet::Label, "green"), "Green");
        assert_eq!(pill_label(Facet::Kind, "pair"), "RAW + JPEG");
        assert_eq!(pill_label(Facet::Edited, "no"), "Not edited");
        assert_eq!(pill_label(Facet::Camera, "X-T5"), "X-T5");
    }

    #[test]
    fn every_fixed_value_has_its_own_row() {
        for facet in Facet::ALL {
            let rows: std::collections::HashSet<String> = facet
                .fixed_values()
                .iter()
                .map(|value| row_label(facet, value))
                .collect();
            assert_eq!(rows.len(), facet.fixed_values().len(), "{facet:?}");
        }
    }
}
