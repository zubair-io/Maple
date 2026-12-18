//! The search field and the Options row beside the filter chips.
use gpui::{accesskit::Role, div, prelude::*, px, AnyElement, Context, SharedString};
use maple_sidecar::ColorLabel;

use crate::{
    app::Browser,
    chrome::{hairline, pill},
    grid::TileSize,
    icons::icon,
    search::{formats, PLACEHOLDER},
    sort::Sort,
    theme,
};

const FIELD_WIDTH: f32 = 200.0;
const FIELD_HEIGHT: f32 = 32.0;

fn label_name(label: ColorLabel) -> &'static str {
    match label {
        ColorLabel::Red => "Red",
        ColorLabel::Orange => "Orange",
        ColorLabel::Yellow => "Yellow",
        ColorLabel::Green => "Green",
        ColorLabel::Blue => "Blue",
        ColorLabel::Purple => "Purple",
    }
}

impl Browser {
    pub(crate) fn search_controls(&self, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let theme = &self.theme;
        let search = &self.grid_menu.search;
        let field = match search.field.clone() {
            Some(field) => div().w(px(FIELD_WIDTH)).child(field).into_any_element(),
            None => hairline(
                div()
                    .id("grid-search")
                    .role(Role::Button)
                    .aria_label(PLACEHOLDER)
                    .w(px(FIELD_WIDTH))
                    .h(px(FIELD_HEIGHT))
                    .px(px(theme::space(1)))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .rounded(px(theme::radius("control")))
                    .border_color(theme.line)
                    .bg(theme.base)
                    .text_color(theme.ink_muted)
                    .cursor_text()
                    .on_click(cx.listener(|this, _, window, cx| this.begin_search(window, cx)))
                    .child(icon("search", 16.0, theme.ink_muted))
                    .child(PLACEHOLDER),
            )
            .into_any_element(),
        };
        let chosen = search.format.is_some() || search.label.is_some();
        let options = pill("Options", search.options_open || chosen, theme)
            .aria_expanded(search.options_open)
            .on_click(cx.listener(|this, _, _, cx| {
                let search = &mut this.grid_menu.search;
                search.options_open = !search.options_open;
                cx.notify();
            }))
            .into_any_element();
        [field, options]
    }

    /// The row under the chips: one format, one colour label, and the thumbnail size.
    pub(crate) fn search_options(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let theme = &self.theme;
        let search = &self.grid_menu.search;
        if !search.options_open {
            return None;
        }
        let heading = |text: &'static str| {
            div()
                .text_size(px(11.0))
                .text_color(theme.ink_muted)
                .child(text)
        };
        let offered = formats(&self.photos);
        let format_chips = (!offered.is_empty()).then(|| {
            let all = pill("All formats", search.format.is_none(), theme)
                .on_click(cx.listener(|this, _, _, cx| this.keep_format(None, cx)));
            let each = offered.into_iter().map(|format| {
                let keep = format.clone();
                pill(
                    SharedString::from(format.clone()),
                    search.format.as_ref() == Some(&format),
                    theme,
                )
                .on_click(
                    cx.listener(move |this, _, _, cx| this.keep_format(Some(keep.clone()), cx)),
                )
            });
            std::iter::once(heading("Format").into_any_element())
                .chain(std::iter::once(all.into_any_element()))
                .chain(each.map(IntoElement::into_any_element))
                .collect::<Vec<_>>()
        });
        let all_labels = pill("All labels", search.label.is_none(), theme)
            .on_click(cx.listener(|this, _, _, cx| this.keep_label(None, cx)));
        let label_chips = ColorLabel::ALL.map(|label| {
            pill(label_name(label), search.label == Some(label), theme)
                .on_click(cx.listener(move |this, _, _, cx| this.keep_label(Some(label), cx)))
        });
        let sort_chips = Sort::ALL.map(|sort| {
            pill(sort.label(), self.grid_menu.sort.order == sort, theme)
                .on_click(cx.listener(move |this, _, _, cx| this.set_sort(sort, cx)))
        });
        let size_chips = TileSize::ALL.map(|size| {
            pill(size.name(), self.tile_size == size, theme).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.tile_size = size;
                    this.save_setting(|settings| settings.thumbnail_size = Some(size.edge()));
                    cx.notify();
                },
            ))
        });
        Some(
            div()
                .id("grid-search-options")
                .role(Role::Group)
                .aria_label("Filter options")
                .flex()
                .flex_none()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .px(px(8.0))
                .pb(px(8.0))
                .bg(theme.bar)
                .children(format_chips.into_iter().flatten())
                .child(heading("Color label"))
                .child(all_labels)
                .children(label_chips)
                .child(heading("Sort"))
                .children(sort_chips)
                .child(heading("Thumbnails"))
                .children(size_chips),
        )
    }
}
