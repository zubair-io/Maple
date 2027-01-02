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
    icons::icon,
    sidebar::{ADD_FOLDER, OPEN_PHOTO},
};

impl Browser {
    /// Opens the photo's folder and shows the photo in Preview, as a double-click in the
    /// grid does. A path the folder scan doesn't list leaves the folder in Browse.
    pub fn open_photo(&mut self, photo: &Path, window: &mut Window, cx: &mut Context<Self>) {
        // The scan lists canonical paths (`\\?\C:\…` on Windows), so match in that form.
        let given = photo.parent().map(Path::to_path_buf);
        let photo = std::fs::canonicalize(photo).unwrap_or_else(|_| photo.to_path_buf());
        let Some(real) = photo.parent() else {
            return;
        };
        // The folder opens as the user knows it (a mapped drive, not the share behind it),
        // so it is found under the folder already saved.
        let folder = given
            .filter(|given| std::fs::canonicalize(given).is_ok_and(|given| given == real))
            .unwrap_or_else(|| crate::folders::plain(real));
        self.open(&folder, window, cx);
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

    /// Filters again and shows the grid from the top.
    pub(crate) fn regrid(&mut self) {
        self.refilter();
        self.scroll = UniformListScrollHandle::new();
        self.elastic.reset();
        self.glide.cancel();
        self.fling.cancel();
    }

    /// Where photo `index` sits in the grid, if the filter shows it.
    /// Brings the photo at `position` into view at the next draw of the grid, once its
    /// width and day gutter match the photos and groups it shows.
    pub(crate) fn scroll_to_position(&self, position: usize) {
        self.reveal.set(Some(position));
    }

    /// Moves the grid no further than it must to show the photo at `position`.
    pub(crate) fn reveal_now(&self, position: usize, placed: &[crate::grid_groups::Placed]) {
        use crate::grid_groups::{Placed, Strip};
        let listing = self.grid_menu.list;
        let holds = |placed: &Placed| matches!(&placed.strip, Strip::Photos(range) if range.contains(&position));
        let Some(at) = placed.iter().position(holds) else {
            return;
        };
        if listing {
            self.scroll
                .scroll_to_item(at, gpui::ScrollStrategy::Nearest);
            return;
        }
        let handle = self.scroll.0.borrow().base_handle.clone();
        let (top, bottom) = (placed[at].top, placed[at].top + placed[at].height);
        let seen = -f32::from(handle.offset().y);
        let viewport = f32::from(handle.bounds().size.height) - self.selection_bar_room();
        let wanted = if top < seen {
            top
        } else if bottom > seen + viewport {
            bottom - viewport
        } else {
            return;
        };
        handle.set_offset(gpui::point(px(0.0), px(-wanted)));
    }

    pub(crate) fn position_of(&self, index: usize) -> Option<usize> {
        self.shown.iter().position(|shown| *shown == index)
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

    /// An open folder with no photos says so quietly under its head (Transit 5.4); with
    /// no folder open, the photo stack, a title, one line of help and the two ways in.
    fn empty_state(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        if self.folder.is_some() {
            return div()
                .id("empty-state")
                .flex_1()
                .px(px(crate::title_row::MARGIN))
                .pt(px(16.0))
                .bg(theme.base)
                .text_size(px(14.0))
                .text_color(theme.ink_muted)
                .child("This folder has no photos of its own.")
                .into_any_element();
        }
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
                    .map(|title| {
                        crate::fonts::light_title(
                            title,
                            f32::from(crate::theme::type_role("title").size),
                        )
                    })
                    .child("No photos yet"),
            )
            .child(
                div()
                    .text_size(px(14.0))
                    .text_color(theme.ink_muted)
                    .text_center()
                    .child("Add a folder to browse its photos, or open a single one."),
            )
            .child(
                div()
                    .mt(px(crate::theme::space(1)))
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap(px(crate::theme::space(1)))
                    .child(
                        crate::overlays::pill_button("empty-add-folder", ADD_FOLDER, true, theme)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.prompt_to_add_folder(window, cx)
                            })),
                    )
                    .child(
                        crate::overlays::pill_button("empty-open-photo", OPEN_PHOTO, false, theme)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.prompt_to_open_photo(window, cx)
                            })),
                    ),
            )
            .into_any_element()
    }

    /// What stands in for the grid while it has nothing to draw: the wait for what the
    /// query reads, or the design's "Nothing here matches" with a way back.
    fn nothing_shown(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let arranging = &self.grid_menu.arranging;
        let waiting = self.waits_for_sidecars() || arranging.reading();
        let callout = f32::from(crate::theme::type_role("callout").size);
        let pane = div()
            .id("nothing-shown")
            .flex_1()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(crate::theme::space(1)))
            .px(px(crate::title_row::MARGIN))
            .pt(px(crate::theme::space(6)));
        if !arranging.filtering() || waiting {
            let text = if waiting {
                "Reading photos\u{2026}"
            } else {
                ""
            };
            return pane
                .text_size(px(callout))
                .text_color(theme.ink_muted)
                .child(text)
                .into_any_element();
        }
        let folder = self
            .folder
            .as_deref()
            .map(crate::folder_menu::name_of)
            .unwrap_or_default();
        pane.child(
            div()
                .map(|title| {
                    crate::fonts::light_title(
                        title,
                        f32::from(crate::theme::type_role("title").size),
                    )
                })
                .child("Nothing here matches"),
        )
        .child(
            div()
                .text_size(px(callout))
                .text_color(theme.ink_muted)
                .child(format!(
                    "No photo in {folder} matches {}.",
                    arranging.input.trim()
                )),
        )
        .child(
            div()
                .mt(px(crate::theme::space(2)))
                .flex()
                .flex_wrap()
                .gap(px(crate::theme::space(1)))
                .children(self.wider_buttons(&folder, cx))
                .child(self.clear_button(cx)),
        )
        .into_any_element()
    }

    fn pill_button(&self, id: &'static str, label: String) -> gpui::Stateful<gpui::Div> {
        let theme = &self.theme;
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label.clone())
            .h(px(f32::from(raw_core::transit_tokens::TRANSIT_TARGET)))
            .px(px(crate::theme::space(3)))
            .flex()
            .items_center()
            .rounded_full()
            .border_1()
            .border_color(theme.line)
            .font_weight(gpui::FontWeight::BOLD)
            .text_size(px(f32::from(crate::theme::type_role("callout").size)))
            .cursor_pointer()
            .hover(|button| button.bg(theme.raised))
            .child(label)
    }

    fn clear_button(&self, cx: &mut Context<Self>) -> AnyElement {
        self.pill_button("clear-filter", "Clear the filter".to_owned())
            .on_click(cx.listener(|this, _, window, cx| this.clear_query(window, cx)))
            .into_any_element()
    }

    /// The same query one scope out, with how many photos it finds there once counted.
    fn wider_buttons(&self, folder: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        use crate::scope::Scope;
        let arranging = &self.grid_menu.arranging;
        let counted = |label: String, count: Option<usize>| match count {
            Some(count) => format!("{label}  {count}"),
            None => label,
        };
        let inside = (arranging.scope == Scope::Folder && !self.subfolders.is_empty()).then(|| {
            let label = counted(format!("Search inside {folder}"), arranging.wider.inside);
            self.pill_button("search-inside", label)
                .on_click(
                    cx.listener(|this, _, window, cx| this.set_scope(Scope::Inside, window, cx)),
                )
                .into_any_element()
        });
        let everywhere =
            (arranging.scope != Scope::Everywhere).then(|| {
                let label = counted("Search everywhere".to_owned(), arranging.wider.everywhere);
                self.pill_button("search-everywhere", label)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.set_scope(Scope::Everywhere, window, cx)
                    }))
                    .into_any_element()
            });
        inside.into_iter().chain(everywhere).collect()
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
        crate::touch::show_canvas(self.mode != Mode::Browse);
        if self.mode == Mode::Preview {
            return self.preview_full(window, cx).into_any_element();
        }
        if self.mode == Mode::Edit {
            return self.editor_screen(window, cx);
        }
        let nothing_here = self.photos.is_empty() && self.subfolders.is_empty();
        let body = if nothing_here {
            self.drive_bench(window, cx);
            self.empty_state(cx)
        } else {
            {
                let all_folded = !self.grid_menu.arranging.sections.is_empty();
                let grid = if self.shown.is_empty() && !all_folded {
                    self.drive_bench(window, cx);
                    self.nothing_shown(cx)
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
        let browsing_photos = self.folder.is_some();
        let inspect = self.inspect_panel(cx);
        let browse = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(self.theme.base)
            .child(self.title_row(crate::sidebar::narrow(window), cx))
            .when(browsing_photos, |content| {
                content.children(self.filter_row(window, cx))
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(body)
                    .children(self.selection_bar(self.photos_pane_width(window), cx))
                    .children(self.error_banner(cx)),
            )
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
