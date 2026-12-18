//! The photo view a grid click opens, laid out as the Airport design's full-screen
//! photo: the photo edge to edge on the base colour, its file name in a chip at the top
//! left, a Close circle at the top right over a small rail (Info, More, Edit), the
//! filmstrip along the bottom, and the Info panel on the right when asked for.
use std::sync::Arc;

use gpui::{
    accesskit::Role, div, img, prelude::*, px, AnyElement, Context, ImageSource, ObjectFit,
    RenderImage, Task, Window,
};
use raw_core::stages::crop::CropPresentation;

use crate::{
    app::{Browser, Mode, Preview},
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

const INSET: f32 = 16.0;
/// Windows lays its caption buttons over the top right corner of the photo.
#[cfg(target_os = "windows")]
const CAPTION_CLEARANCE: f32 = crate::title_row::CAPTION_HEIGHT;
#[cfg(not(target_os = "windows"))]
const CAPTION_CLEARANCE: f32 = 0.0;

/// Preview's own state: the Info panel and the zoom.
pub struct Viewer {
    pub info_open: bool,
    pub info: Option<(usize, PhotoInfo)>,
    pub tags: Option<crate::info_keywords::Tags>,
    info_task: Option<Task<()>>,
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

    fn name_chip(&self) -> impl IntoElement {
        let name = self
            .selection
            .cursor()
            .and_then(|index| self.photos.get(index))
            .map(|photo| photo.name.clone())
            .unwrap_or_default();
        let target = f32::from(raw_core::airport_tokens::AIRPORT_TARGET);
        floating(div().id("preview-filename"), &self.theme)
            .absolute()
            .top(px(INSET + crate::title_row::TRAFFIC_LIGHTS_CLEARANCE))
            .left(px(INSET))
            .max_w(px(480.0))
            .h(px(target))
            .px(px(crate::theme::space(3)))
            .flex()
            .items_center()
            .rounded_full()
            .text_size(px(f32::from(crate::theme::type_role("body").size)))
            .child(div().truncate().child(name))
    }

    /// Close, then the rail under it: Info, More and Edit.
    fn photo_actions(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let ink = theme.ink;
        let target = f32::from(raw_core::airport_tokens::AIRPORT_TARGET);
        let top = if self.viewer.info_open {
            INSET
        } else {
            INSET + CAPTION_CLEARANCE
        };
        let cell = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(label)
                .size(px(target))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
        };
        div()
            .absolute()
            .top(px(top))
            .right(px(INSET))
            .flex()
            .flex_col()
            .gap(px(crate::theme::space(1)))
            .child(
                floating(cell("preview-close", "Close"), theme)
                    .rounded_full()
                    .on_click(cx.listener(|this, _, _, cx| this.show(Mode::Browse, cx)))
                    .child(icon("close", 20.0, ink)),
            )
            .child(
                floating(div().id("preview-actions"), theme)
                    .w(px(target))
                    .flex()
                    .flex_col()
                    .rounded_full()
                    .child(
                        cell("preview-info", "Photo information")
                            .aria_selected(self.viewer.info_open)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_info(cx)))
                            .child(icon(
                                "info",
                                20.0,
                                if self.viewer.info_open {
                                    theme.active
                                } else {
                                    ink
                                },
                            )),
                    )
                    .child(self.title_menu_button(crate::title_row::TitleMenu::Photo, cx))
                    .child(
                        div()
                            .mx(px(crate::theme::space(1)))
                            .h(px(1.0))
                            .bg(theme.line),
                    )
                    .child(
                        cell("preview-edit", "Edit photo")
                            .text_size(px(f32::from(crate::theme::type_role("label").size)))
                            .font_weight(gpui::FontWeight::BOLD)
                            .on_click(cx.listener(|this, _, window, cx| this.edit(window, cx)))
                            .child("Edit"),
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

    pub(crate) fn preview_full(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let photo = self.photo_layer(window, cx);
        let filmstrip = self.filmstrip(window, cx);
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
                    .children(filmstrip)
                    .child(self.name_chip())
                    .child(self.photo_actions(cx)),
            )
            .when(info_open, |view| view.child(self.info_panel(cx)))
            .child(pointer_layer(
                cx.weak_entity(),
                Self::pan_preview,
                Self::end_preview_pan,
            ))
    }
}
