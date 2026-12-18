//! The browse screen's content column, as the Apple app's Mac browse screen lays it out:
//! the toolbar, the filter chips while the folder has photos, any error, then the grid,
//! or the empty state when nothing is shown. The filter state it reads lives here too.
use std::path::Path;

use gpui::{
    accesskit::Role, div, prelude::*, px, AnyElement, Context, UniformListScrollHandle, Window,
};

use crate::{
    app::{free, Browser, Mode},
    chrome::hairline,
    diag,
    filter::GridFilter,
    icons::icon,
};

impl Browser {
    /// Opens the photo's folder and shows the photo in Preview, as a double-click in the
    /// grid does. A path the folder scan doesn't list leaves the folder in Browse.
    pub fn open_photo(&mut self, photo: &Path, window: &mut Window, cx: &mut Context<Self>) {
        // The scan lists canonical paths (`\\?\C:\…` on Windows), so match in that form.
        let photo = std::fs::canonicalize(photo).unwrap_or_else(|_| photo.to_path_buf());
        let Some(folder) = photo.parent() else {
            return;
        };
        self.open(folder, window, cx);
        // An editor whose last save failed stays up to retry or discard.
        if self.editor.is_some() {
            return;
        }
        // A RAW's JPEG has no tile of its own: the pair shows as the RAW's.
        let pair = || {
            let stem = photo.file_stem()?.to_string_lossy().to_lowercase();
            self.photos.iter().position(|listed| {
                listed.kind == crate::library::MediaKind::Raw
                    && listed
                        .path
                        .file_stem()
                        .is_some_and(|listed| listed.to_string_lossy().to_lowercase() == stem)
            })
        };
        let listed = self.photos.iter().position(|listed| listed.path == photo);
        if let Some(index) = listed.or_else(pair) {
            self.select(index, window, cx);
            self.show(Mode::Preview, cx);
        }
    }

    /// Recomputes which photos the grid shows, after the photos, their culling or the
    /// filter changed.
    /// Until the sidecars are read, only All can say what it shows; the Mac waits too.
    pub(crate) fn refilter(&mut self) {
        let search = &self.grid_menu.search;
        self.shown = if self.waits_for_sidecars() {
            Vec::new()
        } else {
            let kept = self
                .filter
                .shown(&self.photos, &self.culling, &self.written_sidecars)
                .into_iter()
                .filter(|index| {
                    let culling = self.culling.get(*index).cloned().unwrap_or_default();
                    !search.narrows() || search.keeps(&self.photos[*index], &culling)
                })
                .collect();
            crate::sort::ordered(kept, &self.photos, &self.culling, &self.grid_menu.sort)
        }
        .into();
        let shown = self.shown.clone();
        self.selection.keep_only(&shown);
    }

    fn waits_for_sidecars(&self) -> bool {
        let reads_sidecars = self.filter != GridFilter::All
            || self.grid_menu.search.label.is_some()
            || self.grid_menu.sort.order == crate::sort::Sort::Rating;
        !self.culling_ready && reads_sidecars
    }

    /// Filters again and shows the grid from the top.
    pub(crate) fn regrid(&mut self) {
        self.refilter();
        self.scroll = UniformListScrollHandle::new();
        self.elastic.reset();
        self.glide.cancel();
        self.fling.cancel();
    }

    /// Where photo `index` sits in the grid, if the filter shows it.
    pub(crate) fn position_of(&self, index: usize) -> Option<usize> {
        self.shown.iter().position(|shown| *shown == index)
    }

    pub(crate) fn set_filter(&mut self, filter: GridFilter, cx: &mut Context<Self>) {
        self.filter = filter;
        self.grid_menu.open = None;
        self.selection.clear();
        self.regrid();
        // Saved inline: the write is a few bytes, and two quick clicks must land in order.
        if let Some(settings) = self.settings.as_ref() {
            let key = filter.key().to_owned();
            if let Err(error) = settings.update(|settings| settings.grid_filter = Some(key)) {
                diag::log(format!("settings: {error}"));
            }
        }
        cx.notify();
    }

    pub(crate) fn toggle_select_mode(&mut self, cx: &mut Context<Self>) {
        self.select_mode = !self.select_mode;
        self.grid_menu.open = None;
        // As on the Mac, multi-select starts with nothing checked and ends back on one photo.
        if self.select_mode {
            self.selection.clear_chosen();
        } else {
            self.selection.leave_multi_select();
        }
        cx.notify();
    }

    /// BrowseEmptyState on the Mac: the photo stack, a title and one line of help.
    fn empty_state(&self) -> impl IntoElement {
        let theme = &self.theme;
        let detail = if self.folder.is_some() {
            "This folder has no supported RAW files."
        } else {
            "Pick a folder in the sidebar, or open one with \u{2318}O."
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
                    .font_weight(gpui::FontWeight::LIGHT)
                    .text_size(px(f32::from(crate::theme::type_role("title").size)))
                    .child("No assets yet"),
            )
            .child(
                div()
                    .text_size(px(14.0))
                    .text_color(theme.ink_muted)
                    .text_center()
                    .child(detail),
            )
    }

    /// The line under the chips while a filter waits for the sidecars or matches nothing.
    fn filter_status(&self) -> Option<impl IntoElement> {
        let search = &self.grid_menu.search;
        let text = if self.waits_for_sidecars() {
            "Filtering photos\u{2026}"
        } else if self.shown.is_empty() && search.typed() && search.reading.is_some() {
            "Reading cameras and lenses\u{2026}"
        } else if self.shown.is_empty() && !self.photos.is_empty() {
            "No matching photos"
        } else {
            return None;
        };
        Some(
            div()
                .px(px(8.0))
                .pb(px(8.0))
                .bg(self.theme.bar)
                .text_size(px(12.0))
                .text_color(self.theme.ink_muted)
                .child(text),
        )
    }

    /// ErrorBanner on the Mac: laid over the top of the grid, in the error colour, with
    /// Retry (when there is something to retry) and a close button.
    fn error_banner(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let theme = &self.theme;
        let error = self.error.clone()?;
        let retry = self.retry.clone().map(|folder| {
            div()
                .id("error-retry")
                .role(Role::Button)
                .aria_label("Retry")
                .text_size(px(11.0))
                .text_color(theme.marker)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| this.open(&folder, window, cx)))
                .child("Retry")
        });
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .p(px(8.0))
                .child(hairline(
                    div()
                        .id("error-banner")
                        .role(Role::Alert)
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .p(px(10.0))
                        .rounded(px(6.0))
                        .bg(theme.error_text.opacity(0.15))
                        .border_color(theme.error_text.opacity(0.4))
                        .child(icon("warning", 16.0, theme.error_text))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .line_clamp(2)
                                .text_size(px(11.0))
                                .text_color(theme.error_text)
                                .child(error),
                        )
                        .children(retry)
                        .child(
                            div()
                                .id("error-dismiss")
                                .role(Role::Button)
                                .aria_label("Dismiss")
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.error = None;
                                    cx.notify();
                                }))
                                .child(icon("close", 12.0, theme.ink_muted)),
                        ),
                )),
        )
    }

    pub(crate) fn content(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        free(window, self.viewer.released.drain(..));
        if self.mode == Mode::Preview {
            return self.preview_full(window, cx).into_any_element();
        }
        if self.mode == Mode::Edit {
            return self.editor_screen(window, cx);
        }
        let nothing_here = self.photos.is_empty() && self.subfolders.is_empty();
        let body = if nothing_here {
            self.drive_bench(window, cx);
            self.empty_state().into_any_element()
        } else {
            {
                let grid = if self.shown.is_empty() {
                    self.drive_bench(window, cx);
                    div().flex_1().into_any_element()
                } else {
                    self.grid(window, cx).into_any_element()
                };
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .children(self.folder_tiles(cx))
                    .child(grid)
                    .into_any_element()
            }
        };
        let browsing_photos = !self.photos.is_empty();
        let inspect = self.inspect_panel(cx);
        let browse = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(self.theme.base)
            .child(self.title_row(cx))
            .when(browsing_photos, |content| {
                content
                    .child(self.filter_chips(cx))
                    .children(self.search_options(cx))
                    .children(self.filter_status())
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(body)
                    .children(self.error_banner(cx)),
            )
            .children(self.selection_bar(cx))
            .children(self.context_menu(cx))
            .children(self.folder_overlays(window, cx));
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .child(browse)
            .children(inspect)
            .into_any_element()
    }
}
