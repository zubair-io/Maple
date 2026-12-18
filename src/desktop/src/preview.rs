//! The photo view a grid click opens, laid out as the Apple app's Mac Preview
//! (PreviewView): the photo fitted edge to edge on the base colour, a floating header
//! (Back, the file name, Info), the navigation rail down the left, and the Info panel on
//! the right. The sidebar and the window toolbar step aside while it shows.
use std::{ops::Range, sync::Arc};

use gpui::{
    accesskit::Role, div, img, prelude::*, px, uniform_list, AnyElement, Context, ImageSource,
    ObjectFit, RenderImage, SharedString, Task, UniformListScrollHandle, Window,
};
use raw_core::stages::crop::CropPresentation;

use crate::{
    app::{free, Browser, Mode, Preview},
    chrome::hairline,
    culling,
    editor::pointer::pointer_layer,
    icons::icon,
    info::{self, PhotoInfo},
    keywords,
    theme::Theme,
    tiles::Tile,
    zoom::Zoom,
};

const HEADER_HEIGHT: f32 = 44.0;
const HEADER_MAX_WIDTH: f32 = 600.0;
const RAIL_THUMB: (f32, f32) = (90.0, 60.0);
const RAIL_ROW: (f32, f32) = (56.0, 44.0);
const RAIL_GAP: f32 = 6.0;
const RAIL_MAX_HEIGHT: f32 = 480.0;
const RAIL_TOGGLE_HEIGHT: f32 = 44.0;
const RAIL_INSET: f32 = 12.0;

/// Preview's own state: the Info panel (open by default, as on the Mac) and the rail.
pub struct Viewer {
    pub info_open: bool,
    pub info: Option<(usize, PhotoInfo)>,
    pub tags: Option<crate::info_keywords::Tags>,
    info_task: Option<Task<()>>,
    pub rail_list: bool,
    rail_scroll: UniformListScrollHandle,
    pub zoom: Zoom,
    /// The develop that will replace an edited photo's camera preview.
    pub developing: Option<Task<()>>,
    /// The photo Preview shows developed, with the crop that sizes it.
    pub developed: Option<(usize, raw_core::types::Crop)>,
    /// Images dropped where no window was at hand; the next frame frees them.
    pub released: Vec<Arc<RenderImage>>,
}

impl Viewer {
    pub fn new(info_open: bool) -> Self {
        Self {
            info_open,
            info: None,
            tags: None,
            info_task: None,
            rail_list: false,
            rail_scroll: UniformListScrollHandle::new(),
            zoom: Zoom::default(),
            developing: None,
            developed: None,
            released: Vec::new(),
        }
    }

    /// Drops what was read for another folder's photos.
    pub fn forget(&mut self) {
        self.info = None;
        self.tags = None;
        self.info_task = None;
    }
}

/// The Mac's floating glass, from the Airport palette: base at 92 % with a line edge.
pub(crate) fn floating(
    element: gpui::Stateful<gpui::Div>,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    hairline(element)
        .occlude()
        .bg(theme.base.opacity(0.92))
        .border_color(theme.line)
}

impl Browser {
    /// Reads the photo's camera details off the UI thread when Preview shows it.
    pub(crate) fn load_info(&mut self, index: usize, cx: &mut Context<Self>) {
        self.viewer.forget();
        let released = self.viewer.zoom.reset(None);
        self.viewer.released.extend(released);
        let Some(photo) = self.photos.get(index).cloned() else {
            return;
        };
        if self.mode != Mode::Preview {
            return;
        }
        let read = cx
            .background_executor()
            .spawn(async move { (info::read(&photo), keywords::read(&photo)) });
        self.viewer.info_task = Some(cx.spawn(async move |this, cx| {
            let (read, carried) = read.await;
            let _ = this.update(cx, |this, cx| {
                this.viewer.info = Some((index, read));
                this.show_tags(index, carried.map(|carried| carried.words), cx);
                cx.notify();
            });
        }));
        if let Some(position) = self.position_of(index) {
            self.viewer
                .rail_scroll
                .scroll_to_item(position, gpui::ScrollStrategy::Center);
        }
    }

    fn photo_layer(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let base = self.theme.base;
        let cursor = self.selection.cursor();
        let from_header = self
            .viewer
            .info
            .as_ref()
            .filter(|(index, _)| Some(*index) == cursor)
            .and_then(|(_, info)| info.dimensions);
        let cropped = self
            .viewer
            .developed
            .as_ref()
            .filter(|(index, _)| Some(*index) == cursor)
            .map(|(_, crop)| crop);
        self.viewer.zoom.native = from_header
            .map(|(width, height)| match cropped {
                Some(crop) => CropPresentation::new(crop, width, height).dims,
                None => (width, height),
            })
            .map(|(width, height)| (width as f32, height as f32));
        self.follow_geometry(window, cx);
        let fitted = |image| {
            img(ImageSource::Render(image))
                .absolute()
                .inset_0()
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element()
        };
        let body = match &self.preview {
            Preview::Ready(_, pixels) => self.zoomed_photo(pixels.image.clone(), window),
            Preview::Failed(..) => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(icon("photo", 56.0, self.theme.ink_muted))
                .into_any_element(),
            Preview::Empty => div().into_any_element(),
            // The grid's tile stands in until the larger image arrives, as on the Mac.
            Preview::Loading(index) => {
                let index = *index;
                match self.tiles.as_mut().map(|tiles| tiles.tile(index)) {
                    Some(Tile::Ready(pixels)) => fitted(pixels.image.clone()),
                    _ => div().into_any_element(),
                }
            }
        };
        let caption = self
            .selection
            .cursor()
            .and_then(|index| {
                Some(culling::spoken(
                    &self.photos.get(index)?.name,
                    self.culling.get(index),
                ))
            })
            .unwrap_or_default();
        let layer = div()
            .id("preview-full")
            .role(Role::Image)
            .aria_label(caption)
            .absolute()
            .inset_0()
            .bg(base)
            .child(body);
        self.zoom_input(layer, cx)
            .child(self.zoom_badge(window, cx))
            .into_any_element()
    }

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ink = self.theme.ink;
        let name = self
            .selection
            .cursor()
            .and_then(|index| self.photos.get(index))
            .map(|photo| photo.name.clone())
            .unwrap_or_default();
        div()
            .absolute()
            .top(px(8.0))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .w_full()
                    .max_w(px(HEADER_MAX_WIDTH))
                    .px(px(20.0))
                    .flex()
                    .gap(px(12.0))
                    .child(
                        floating(div().id("preview-back"), &self.theme)
                            .role(Role::Button)
                            .aria_label("Back")
                            .size(px(HEADER_HEIGHT))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| this.show(Mode::Browse, cx)))
                            .child(icon("chevron_left", 22.0, ink)),
                    )
                    .child(
                        floating(div().id("preview-filename"), &self.theme)
                            .flex_1()
                            .min_w_0()
                            .h(px(HEADER_HEIGHT))
                            .px(px(12.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_size(px(16.0))
                            .child(div().truncate().child(name)),
                    )
                    .child(
                        floating(div().id("preview-actions"), &self.theme)
                            .h(px(HEADER_HEIGHT))
                            .px(px(4.0))
                            .flex()
                            .items_center()
                            .rounded_full()
                            .child(
                                div()
                                    .id("preview-edit")
                                    .role(Role::Button)
                                    .aria_label("Edit photo")
                                    .size(px(HEADER_HEIGHT))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.edit(window, cx)),
                                    )
                                    .child(icon("edit", 22.0, ink)),
                            )
                            .child(
                                div()
                                    .id("preview-info")
                                    .role(Role::Button)
                                    .aria_label("Photo information")
                                    .aria_selected(self.viewer.info_open)
                                    .size(px(HEADER_HEIGHT))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| this.toggle_info(cx)))
                                    .child(icon("info", 22.0, ink)),
                            ),
                    ),
            )
    }

    pub(crate) fn toggle_info(&mut self, cx: &mut Context<Self>) {
        self.viewer.info_open = !self.viewer.info_open;
        if let Some(settings) = self.settings.as_ref() {
            let open = self.viewer.info_open;
            if let Err(error) = settings.update(|settings| settings.preview_info_open = Some(open))
            {
                crate::diag::log(format!("settings: {error}"));
            }
        }
        cx.notify();
    }

    fn rail_width(&self) -> f32 {
        if self.viewer.rail_list {
            224.0
        } else {
            106.0
        }
    }

    /// How far the rail reaches in from the left edge, so a photo can fit beside it.
    pub(crate) fn rail_reach(&self) -> f32 {
        RAIL_INSET + self.rail_width()
    }

    /// Preview's filmstrip / photo list; the editor shows the same rail.
    pub(crate) fn rail(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let ink = self.theme.ink;
        let list = self.viewer.rail_list;
        let width = self.rail_width();
        let item_height = if list {
            RAIL_ROW.1 + 8.0 + 2.0
        } else {
            RAIL_THUMB.1 + RAIL_GAP
        };
        let (toggle_glyph, toggle_text, toggle_label) = if list {
            ("movie", "Filmstrip", "Show filmstrip")
        } else {
            ("list", "Photo list", "Show photo list")
        };
        let count = self.shown.len();
        let height = (RAIL_TOGGLE_HEIGHT + count as f32 * item_height + 12.0).min(RAIL_MAX_HEIGHT);
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(RAIL_INSET))
            .flex()
            .items_center()
            .child(
                floating(div().id("preview-rail"), &self.theme)
                    .w(px(width))
                    .h(px(height))
                    .p(px(6.0))
                    .rounded(px(14.0))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("preview-rail-toggle")
                            .role(Role::Button)
                            .aria_label(toggle_label)
                            .min_h(px(RAIL_TOGGLE_HEIGHT))
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(4.0))
                            .cursor_pointer()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_size(px(12.0))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.viewer.rail_list = !this.viewer.rail_list;
                                cx.notify();
                            }))
                            .child(icon(toggle_glyph, 16.0, ink))
                            .child(toggle_text),
                    )
                    .child(
                        uniform_list(
                            "preview-rail-items",
                            count,
                            cx.processor(move |this, range: Range<usize>, window, cx| {
                                this.rail_items(range, window, cx)
                            }),
                        )
                        .track_scroll(&self.viewer.rail_scroll)
                        .flex_1(),
                    ),
            )
    }

    fn rail_items(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let page = range.len().max(1);
        if let Some(tiles) = self.tiles.as_mut() {
            let evicted = tiles.want(range.clone(), page, &self.shown);
            free(window, evicted);
        }
        let list = self.viewer.rail_list;
        let cursor = self.selection.cursor();
        let marker = self.theme.marker;
        range
            .map(|position| {
                let index = self.shown[position];
                let name = self.photos[index].name.clone();
                let current = cursor == Some(index);
                let (thumb_width, thumb_height) = if list { RAIL_ROW } else { RAIL_THUMB };
                let image = match self.tiles.as_mut().map(|tiles| tiles.tile(index)) {
                    Some(Tile::Ready(pixels)) => img(ImageSource::Render(pixels.image.clone()))
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .into_any_element(),
                    _ => div().into_any_element(),
                };
                let thumb = div()
                    .w(px(thumb_width))
                    .h(px(thumb_height))
                    .flex_none()
                    .relative()
                    .overflow_hidden()
                    .rounded(px(6.0))
                    .bg(self.theme.base)
                    .child(image)
                    .when(current && !list, |thumb| {
                        thumb.child(
                            div()
                                .absolute()
                                .inset_0()
                                .rounded(px(6.0))
                                .border_2()
                                .border_color(marker),
                        )
                    });
                div()
                    .id(SharedString::from(format!("rail:{index}")))
                    .role(Role::ListBoxOption)
                    .aria_label(name.clone())
                    .aria_selected(current)
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if this.mode == Mode::Edit {
                            this.edit_other(index, window, cx);
                        } else {
                            this.choose(index, crate::selection::Extend::Replace, window, cx);
                        }
                    }))
                    .map(|item| {
                        if list {
                            item.p(px(4.0))
                                .mb(px(2.0))
                                .min_h(px(52.0))
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .rounded(px(8.0))
                                .when(current, |item| item.bg(marker.opacity(0.2)))
                                .child(thumb)
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .line_clamp(2)
                                        .text_size(px(12.0))
                                        .child(name),
                                )
                        } else {
                            item.pb(px(RAIL_GAP)).child(thumb)
                        }
                    })
                    .into_any_element()
            })
            .collect()
    }

    pub(crate) fn preview_full(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let photo = self.photo_layer(window, cx);
        let info_open = self.viewer.info_open;
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(photo)
                    .child(self.rail(cx))
                    .child(self.header(cx)),
            )
            .when(info_open, |view| view.child(self.info_panel(cx)))
            .child(pointer_layer(
                cx.weak_entity(),
                Self::pan_preview,
                Self::end_preview_pan,
            ))
    }
}
