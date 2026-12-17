//! The Mac grid's bar under the photos in multi-select mode (`PanoSelectionBar`): Select
//! All or Deselect All, how many are selected, Export… and Batch Rename…. The Mac's other
//! batch buttons (merge to panorama, metadata, settings) open screens this shell
//! doesn't have yet.
use gpui::{accesskit::Role, div, prelude::*, px, Context, FontWeight, SharedString};

use crate::{app::Browser, theme::ui_token};

/// The Mac's wording for the count under the grid.
pub(crate) fn count_label(selected: usize) -> String {
    match selected {
        0 => "Nothing selected".to_owned(),
        1 => "1 selected".to_owned(),
        many => format!("{many} selected"),
    }
}

impl Browser {
    fn all_shown_selected(&self) -> bool {
        !self.shown.is_empty()
            && self
                .shown
                .iter()
                .all(|&index| self.selection.contains(index))
    }

    pub(crate) fn selection_bar(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if !self.select_mode {
            return None;
        }
        let theme = &self.theme;
        let all_selected = self.all_shown_selected();
        let (label, spoken) = if all_selected {
            ("Deselect All", "Deselect all images")
        } else {
            ("Select All", "Select all images")
        };
        let selected = self.selection.len();
        let enabled = !self.shown.is_empty();
        let toggle = div()
            .id("selection-bar-select-all")
            .aria_label(SharedString::from(spoken))
            .min_w(px(44.0))
            .min_h(px(44.0))
            .flex()
            .items_center()
            .justify_center()
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(8.0))
            .text_size(px(13.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.ink)
            .when(!enabled, |button| button.opacity(0.4))
            .when(enabled, |button| {
                button
                    .hover(|button| button.bg(ui_token("surface_hover")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.all_shown_selected() {
                            this.selection.clear_chosen();
                        } else {
                            let shown = this.shown.clone();
                            this.selection.all(&shown);
                        }
                        cx.notify();
                    }))
            })
            .child(label);
        let has_chosen = selected > 0;
        let action = |id: &'static str, label: &'static str, spoken: String| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(SharedString::from(spoken))
                .min_h(px(44.0))
                .flex()
                .items_center()
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(8.0))
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.ink)
                .when(!has_chosen, |button| button.opacity(0.4))
                .when(has_chosen, |button| {
                    button.hover(|button| button.bg(ui_token("surface_hover")))
                })
                .child(label)
        };
        let export = action(
            "selection-bar-export",
            crate::export_sheet::LABEL,
            format!("Export {selected} selected images"),
        )
        .when(has_chosen, |button| {
            button.on_click(cx.listener(|this, _, _, cx| this.export_selected(cx)))
        });
        let batch_rename = action(
            "selection-bar-batch-rename",
            crate::batch_rename_sheet::LABEL,
            format!("Batch rename {selected} selected images"),
        )
        .when(has_chosen, |button| {
            button.on_click(cx.listener(|this, _, window, cx| this.begin_batch_rename(window, cx)))
        });
        Some(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .child(div().h(px(0.5)).bg(theme.line))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.0))
                        .px(px(16.0))
                        .py(px(10.0))
                        .bg(theme.bar)
                        .child(toggle)
                        .child(div().flex_1())
                        .child(
                            div()
                                .id("selection-bar-count")
                                .aria_label(SharedString::from(format!(
                                    "{selected} images selected"
                                )))
                                .text_size(px(15.0))
                                .text_color(theme.ink_muted)
                                .child(count_label(selected)),
                        )
                        .child(div().flex_1())
                        .child(export)
                        .child(batch_rename),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::count_label;

    #[test]
    fn counts_read_as_on_the_mac() {
        assert_eq!(count_label(0), "Nothing selected");
        assert_eq!(count_label(1), "1 selected");
        assert_eq!(count_label(12), "12 selected");
    }
}
