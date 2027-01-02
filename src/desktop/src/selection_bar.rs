//! The Transit 5.4 selection bar: it floats over the foot of the grid while photos are
//! checked, with how many, their stars, a pick flag, Move to, Merge Panorama, Export and Done.
//! More holds what else the checked photos can do.
use gpui::{
    accesskit::{Live, Role},
    div, point,
    prelude::*,
    px, AnyElement, BoxShadow, Context, FontWeight, SharedString,
};
use maple_sidecar::Flag;

use crate::{
    app::Browser,
    culling::{Change, Culling},
    inspect::{shared_flag, shared_rating},
    theme,
    title_menu::TitleMenu,
    transfer_sheet,
};

/// What the grid leaves under its last line so the bar never covers a photo for good.
const ROOM: f32 = 96.0;
/// The narrowest pane that fits Merge Panorama in words; below it the button is an icon.
const WORDS_PANE: f32 = 580.0;
const MERGE_LABEL: &str = "Merge Panorama";
/// How far a button fades while the checked photos can't use it.
const DIMMED: f32 = 0.4;
const RATINGS: [&str; 6] = [
    "No stars", "1 star", "2 stars", "3 stars", "4 stars", "5 stars",
];

pub(crate) fn count_label(selected: usize) -> String {
    match selected {
        0 => "Nothing selected".to_owned(),
        1 => "1 selected".to_owned(),
        many => format!("{many} selected"),
    }
}

/// The flag button picks the checked photos, or unpicks them when all are picks.
fn flag_after(shared: Option<Flag>) -> Flag {
    if shared == Some(Flag::Pick) {
        Flag::Unflagged
    } else {
        Flag::Pick
    }
}

impl Browser {
    fn selection_bar_shown(&self) -> bool {
        self.select_mode && !self.selection.is_empty()
    }

    pub(crate) fn selection_bar_room(&self) -> f32 {
        if self.selection_bar_shown() {
            ROOM
        } else {
            0.0
        }
    }

    fn all_shown_selected(&self) -> bool {
        !self.shown.is_empty()
            && self
                .shown
                .iter()
                .all(|&index| self.selection.contains(index))
    }

    fn checked_culling(&self) -> Vec<Culling> {
        self.selection
            .targets()
            .into_iter()
            .map(|index| self.culling.get(index).cloned().unwrap_or_default())
            .collect()
    }

    /// The Rate menu: no stars to five, with the rating the checked photos share marked.
    pub(crate) fn rating_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let shared = shared_rating(&self.checked_culling());
        (0u8..)
            .zip(RATINGS)
            .map(|(rating, label)| {
                self.menu_row(
                    label,
                    "",
                    Some(shared == Some(rating)),
                    cx,
                    move |this, _, cx| this.change(Change::Rating(rating), cx),
                )
            })
            .collect()
    }

    /// More's rows while selecting: only those the checked photos allow.
    pub(crate) fn selection_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if !self.select_mode || self.shown.is_empty() {
            return Vec::new();
        }
        let checked = !self.selection.is_empty();
        let all = if self.all_shown_selected() {
            self.menu_row("Deselect All", "", None, cx, |this, _, _| {
                this.selection.clear_chosen()
            })
        } else {
            self.menu_row("Select All", "", None, cx, |this, _, _| {
                let shown = this.shown.clone();
                this.selection.all(&shown);
            })
        };
        let sync = self.can_sync_settings().then(|| {
            self.menu_row(transfer_sheet::SYNC_LABEL, "", None, cx, |this, _, cx| {
                this.sync_settings(cx)
            })
        });
        let copy = self.can_copy_settings().then(|| {
            self.menu_row(transfer_sheet::COPY_LABEL, "", None, cx, |this, _, cx| {
                this.copy_settings(cx)
            })
        });
        let paste = self.can_paste_settings().then(|| {
            self.menu_row(transfer_sheet::PASTE_LABEL, "", None, cx, |this, _, cx| {
                this.paste_settings(cx)
            })
        });
        let keywords = checked.then(|| {
            self.menu_row(
                crate::keywords_sheet::LABEL,
                "",
                None,
                cx,
                |this, window, cx| this.begin_keywords(window, cx),
            )
        });
        let panorama = self.can_merge_panorama().then(|| {
            self.menu_row(crate::panorama_sheet::LABEL, "", None, cx, |this, _, cx| {
                this.begin_panorama(cx)
            })
        });
        let rename = checked.then(|| {
            self.menu_row(
                crate::batch_rename_sheet::LABEL,
                "",
                None,
                cx,
                |this, window, cx| this.begin_batch_rename(window, cx),
            )
        });
        let rule = div()
            .my(px(theme::space(0)))
            .h(px(1.0))
            .bg(self.theme.line)
            .into_any_element();
        std::iter::once(all)
            .chain(sync)
            .chain(copy)
            .chain(paste)
            .chain(keywords)
            .chain(panorama)
            .chain(rename)
            .chain(std::iter::once(rule))
            .collect()
    }

    pub(crate) fn selection_bar(
        &self,
        pane_width: f32,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        if !self.selection_bar_shown() {
            return None;
        }
        let theme = &self.theme;
        let selected = self.selection.len();
        let flag = flag_after(shared_flag(&self.checked_culling()));
        let (flag_glyph, flag_label) = if flag == Flag::Pick {
            ("flag", "Pick")
        } else {
            ("flag_filled", "Unpick")
        };
        let label = theme::type_role("label");
        let words = |id: &'static str, text: &'static str| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(text)
                .h(px(f32::from(raw_core::transit_tokens::TRANSIT_TARGET)))
                .flex_none()
                .flex()
                .items_center()
                .px(px(theme::space(2)))
                .rounded(px(theme::radius("control")))
                .text_size(px(f32::from(label.size)))
                .font_weight(FontWeight::BOLD)
                .hover(|button| button.bg(theme.raised))
                .cursor_pointer()
                .child(text)
        };
        let mergeable = self.can_merge_panorama();
        let merge = if pane_width < WORDS_PANE {
            self.title_button(
                "selection-bar-panorama",
                "panorama_horizontal",
                MERGE_LABEL,
                false,
                cx.listener(|this, _, _, cx| this.begin_panorama(cx)),
            )
        } else {
            words("selection-bar-panorama", MERGE_LABEL)
                .on_click(cx.listener(|this, _, _, cx| this.begin_panorama(cx)))
        };
        let bar = div()
            .id("selection-bar")
            .role(Role::Toolbar)
            .aria_label("Selected photos")
            .flex()
            .items_center()
            .gap(px(theme::space(0)))
            .p(px(6.0))
            .pl(px(20.0))
            .rounded(px(theme::radius("control")))
            .bg(theme.float)
            .border_1()
            .border_color(theme.line)
            .shadow(vec![BoxShadow {
                color: gpui::black().opacity(0.4),
                offset: point(px(0.0), px(12.0)),
                blur_radius: px(32.0),
                spread_radius: px(0.0),
                inset: false,
            }])
            .occlude()
            .child(
                div()
                    .id("selection-bar-count")
                    .role(Role::Status)
                    .aria_live(Live::Polite)
                    .aria_label(SharedString::from(count_label(selected)))
                    .flex_none()
                    .mr(px(12.0))
                    .text_size(px(f32::from(theme::type_role("callout").size)))
                    .font_weight(FontWeight::BOLD)
                    .child(count_label(selected)),
            )
            .child(self.title_menu_button(TitleMenu::Rate, cx))
            .child(self.title_button(
                "selection-bar-flag",
                flag_glyph,
                flag_label,
                false,
                cx.listener(move |this, _, _, cx| this.change(Change::Flag(flag), cx)),
            ))
            .child(
                words("selection-bar-move", "Move to")
                    .on_click(cx.listener(|this, _, window, cx| this.begin_photo_move(window, cx))),
            )
            .child(merge.when(!mergeable, |button| button.opacity(DIMMED).cursor_default()))
            .child(self.title_button(
                "selection-bar-export",
                "ios_share",
                "Export",
                false,
                cx.listener(|this, _, _, cx| this.export_selected(cx)),
            ))
            .child(
                words("selection-bar-done", "Done")
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_select_mode(cx))),
            );
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(theme::space(2)))
                .flex()
                .justify_center()
                .child(bar),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_count_reads_in_words() {
        assert_eq!(count_label(0), "Nothing selected");
        assert_eq!(count_label(1), "1 selected");
        assert_eq!(count_label(12), "12 selected");
    }

    #[test]
    fn the_flag_button_unpicks_only_when_every_photo_is_a_pick() {
        assert_eq!(flag_after(Some(Flag::Pick)), Flag::Unflagged);
        assert_eq!(flag_after(Some(Flag::Reject)), Flag::Pick);
        assert_eq!(flag_after(None), Flag::Pick);
    }
}
