//! The browse screen's content column, as the Apple app's Mac browse screen lays it out:
//! the toolbar, the filter chips while the folder has photos, any error, then the grid,
//! or the empty state when nothing is shown. The filter state it reads lives here too.
use gpui::{
    accesskit::Role, div, prelude::*, px, AnyElement, Context, UniformListScrollHandle, Window,
};

use crate::{
    app::{Browser, Mode},
    diag,
    filter::GridFilter,
    icons::icon,
};

impl Browser {
    /// Recomputes which photos the grid shows, after the photos, their culling or the
    /// filter changed.
    pub(crate) fn refilter(&mut self) {
        self.shown = self.filter.shown(&self.photos, &self.culling).into();
    }

    /// Where photo `index` sits in the grid, if the filter shows it.
    pub(crate) fn position_of(&self, index: usize) -> Option<usize> {
        self.shown.binary_search(&index).ok()
    }

    pub(crate) fn set_filter(&mut self, filter: GridFilter, cx: &mut Context<Self>) {
        self.filter = filter;
        self.refilter();
        self.scroll = UniformListScrollHandle::new();
        self.elastic.reset();
        self.glide.cancel();
        self.fling.cancel();
        if let Some(settings) = self.settings.clone() {
            let label = filter.label().to_owned();
            cx.background_executor()
                .spawn(async move {
                    if let Err(error) =
                        settings.update(|settings| settings.grid_filter = Some(label))
                    {
                        diag::log(format!("settings: {error}"));
                    }
                })
                .detach();
        }
        cx.notify();
    }

    pub(crate) fn toggle_select_mode(&mut self, cx: &mut Context<Self>) {
        self.select_mode = !self.select_mode;
        if !self.select_mode {
            self.selection.clear();
        }
        cx.notify();
    }

    /// BrowseEmptyState on the Mac: the photo stack, a title and one line of help.
    fn empty_state(&self) -> impl IntoElement {
        let theme = &self.theme;
        let (title, detail) = match (&self.folder, self.photos.is_empty()) {
            (None, _) => (
                "No assets yet",
                "Pick a folder or add one with + in the sidebar.",
            ),
            (Some(_), true) => ("No assets yet", "This folder has no photos Maple can open."),
            (Some(_), false) => ("No matching photos", "Choose All to see every photo."),
        };
        div()
            .id("empty-state")
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.0))
            .p(px(24.0))
            .bg(theme.base)
            .child(icon("photo_library", 36.0, theme.ink_muted))
            .child(
                div()
                    .font_family("Merriweather")
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_size(px(17.0))
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(14.0))
                    .text_color(theme.ink_muted)
                    .child(detail),
            )
    }

    fn error_banner(&self) -> Option<impl IntoElement> {
        let theme = &self.theme;
        self.error.clone().map(|error| {
            div()
                .id("error-banner")
                .role(Role::Alert)
                .mx(px(8.0))
                .mb(px(8.0))
                .px(px(12.0))
                .py(px(8.0))
                .rounded(px(8.0))
                .bg(theme.float)
                .text_size(px(13.0))
                .child(error)
        })
    }

    pub(crate) fn content(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let body = match self.mode {
            Mode::Preview => self.preview_full().into_any_element(),
            Mode::Browse if self.shown.is_empty() => self.empty_state().into_any_element(),
            Mode::Browse => self.grid(window, cx).into_any_element(),
        };
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(self.theme.base)
            .child(self.toolbar(cx))
            .when(
                self.mode == Mode::Browse && !self.photos.is_empty(),
                |content| content.child(self.filter_chips(cx)),
            )
            .children(self.error_banner())
            .child(body)
            .into_any_element()
    }
}
