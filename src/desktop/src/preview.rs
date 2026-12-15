//! The selected photo: in a pane beside the grid while browsing, or filling the window in Preview.
use gpui::{accesskit::Role, div, img, prelude::*, px, AnyElement, ImageSource, ObjectFit};

use crate::{
    app::{Browser, Preview},
    culling, theme,
};

pub const PREVIEW_PANE_WIDTH: f32 = 400.0;

impl Browser {
    fn shown_photo(&self) -> (AnyElement, String) {
        let caption = |index: usize| {
            self.photos
                .get(index)
                .map(|photo| culling::spoken(&photo.name, self.culling.get(index)))
                .unwrap_or_default()
        };
        match &self.preview {
            Preview::Empty => (
                div().child("Select a photo").into_any_element(),
                String::new(),
            ),
            Preview::Loading(index) => (div().into_any_element(), caption(*index)),
            Preview::Failed(index, error) => (
                div().child(error.clone()).into_any_element(),
                caption(*index),
            ),
            Preview::Ready(index, pixels) => (
                img(ImageSource::Render(pixels.image.clone()))
                    .size_full()
                    .object_fit(ObjectFit::Contain)
                    .into_any_element(),
                caption(*index),
            ),
        }
    }

    fn photo_area(&self, id: &'static str, inset: f32) -> impl IntoElement {
        let theme = &self.theme;
        let (body, caption) = self.shown_photo();
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .id(id)
                    .role(Role::Image)
                    .aria_label(caption.clone())
                    .flex_1()
                    .min_h_0()
                    .m(px(inset))
                    .bg(theme.photo)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(theme.ink_muted)
                    .child(body),
            )
            .child(
                div()
                    .px(px(theme::space(3)))
                    .pb(px(theme::space(3)))
                    .text_size(px(13.0))
                    .child(caption),
            )
    }

    pub(crate) fn preview_pane(&self) -> impl IntoElement {
        let theme = &self.theme;
        div()
            .w(px(PREVIEW_PANE_WIDTH))
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.side)
            .border_l_1()
            .border_color(theme.line)
            .child(self.photo_area("preview-pane", theme::space(3)))
    }

    pub(crate) fn preview_full(&self) -> impl IntoElement {
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(self.theme.base)
            .child(self.photo_area("preview-full", 0.0))
    }
}
