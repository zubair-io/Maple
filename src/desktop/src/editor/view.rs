//! The editor screen, laid out as the Mac editor: the photo developed live on the
//! canvas, a floating header (Done, the file name), and the adjustments panel on the
//! right. Opened by Preview's pencil; Done or Esc returns to Preview.
use std::sync::Arc;

use futures::StreamExt;
use gpui::{
    accesskit::Role, div, img, prelude::*, px, AnyElement, Context, ImageSource, MouseButton,
    MouseMoveEvent, ObjectFit, RenderImage, Window,
};

use super::{render::Delivered, Editor, Event, Opened, State};
use crate::{
    app::{free, Browser, Mode, Preview},
    diag,
    icons::icon,
    preview::floating,
    tiles::Tile,
};

pub(crate) const PANEL_WIDTH: f32 = 300.0;
const HEADER_HEIGHT: f32 = 44.0;
const HEADER_MAX_WIDTH: f32 = 600.0;

impl Browser {
    /// Opens the editor on the photo Preview shows.
    pub(crate) fn edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.selection.cursor() else {
            return;
        };
        let Some(photo) = self.photos.get(index).cloned() else {
            return;
        };
        let mut editor = Editor::new(index, photo.clone());
        let (send, mut events) = futures::channel::mpsc::unbounded::<Event>();
        let read = cx
            .background_executor()
            .spawn(async move { Opened::read(&photo) });
        editor.task = Some(cx.spawn_in(window, async move |this, cx| {
            let opened = read.await;
            let started = this.update(cx, |this, cx| {
                let Some(editor) = this.editor.as_mut() else {
                    return;
                };
                match opened {
                    Ok(opened) => {
                        editor.opened(opened, move |event| send.unbounded_send(event).is_ok())
                    }
                    Err(error) => {
                        diag::log(format!("editor: {}: {error}", editor.photo.name));
                        editor.state = State::Failed(error.into());
                    }
                }
                cx.notify();
            });
            if started.is_err() {
                return;
            }
            while let Some(event) = events.next().await {
                let handled =
                    this.update_in(cx, |this, window, cx| this.editor_event(event, window, cx));
                if handled.is_err() {
                    break;
                }
            }
        }));
        self.editor = Some(editor);
        self.switching_to(Mode::Edit);
        self.mode = Mode::Edit;
        cx.notify();
    }

    /// Saves the last edit and returns to Preview.
    pub(crate) fn leave_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mut editor) = self.editor.take() {
            if !editor.close() {
                diag::log("editor: closed with a save still queued");
            }
            free(window, editor.shown.take().map(|(image, _)| image));
        }
        self.mode = Mode::Preview;
        cx.notify();
    }

    fn editor_event(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        match event {
            Event::Frame(Delivered::Frame(frame)) => {
                free(window, editor.adopt_frame(frame));
            }
            Event::Frame(Delivered::Failed(error)) => {
                diag::log(format!("editor: render: {error}"));
                editor.error = Some(error.into());
            }
            Event::WhiteBalanceEstimated(pair) => editor.adopt_estimate(pair),
            Event::Saved(saved) => {
                let sidecar = saved.sidecar.clone();
                match editor.adopt_saved(*saved) {
                    Ok(()) => self.saved_edit(&sidecar),
                    Err(error) => {
                        diag::log(format!("editor: save {}: {error}", sidecar.display()));
                        editor.error = Some(format!("Couldn't save: {error}").into());
                    }
                }
            }
        }
        cx.notify();
    }

    /// The grid's Edited badge and filter follow a saved develop edit.
    fn saved_edit(&mut self, sidecar: &std::path::Path) {
        let edited = self
            .editor
            .as_ref()
            .and_then(Editor::session)
            .map(|session| session.document.model.has_render_adjustments());
        let Some(edited) = edited else {
            return;
        };
        let backing = self.backed_by(sidecar).to_vec();
        crate::culling::change_local(
            &mut self.culling,
            &mut self.changed_since_read,
            &backing,
            |culling| crate::culling::Culling {
                edited,
                ..culling.clone()
            },
        );
        self.written_sidecars.insert(sidecar.to_path_buf());
        self.refilter();
    }

    pub(crate) fn editor_screen(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Preview's image (or the grid's tile) stands in until the first frame is
        // developed, so opening the editor never goes black.
        let standin = self.editor_standin();
        let Some(editor) = self.editor.as_mut() else {
            return div().into_any_element();
        };
        let viewport = window.viewport_size();
        let scale = window.scale_factor();
        let canvas_px = (
            ((f32::from(viewport.width) - PANEL_WIDTH).max(1.0) * scale) as u32,
            (f32::from(viewport.height) * scale) as u32,
        );
        editor.set_viewport(canvas_px);
        let theme = &self.theme;
        let fitted = |image| {
            img(ImageSource::Render(image))
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element()
        };
        let body = match (&editor.shown, &editor.state, standin) {
            (Some((image, _)), _, _) => {
                let size = image.size(0);
                let frame = (size.width.0.max(0) as u32, size.height.0.max(0) as u32);
                match placement(frame, canvas_px) {
                    // A sharp frame developed for this canvas is drawn pixel for pixel:
                    // any resample, even 1 %, softens the whole photo.
                    Some((left, top)) => img(ImageSource::Render(image.clone()))
                        .absolute()
                        .left(px(left as f32 / scale))
                        .top(px(top as f32 / scale))
                        .w(px(frame.0 as f32 / scale))
                        .h(px(frame.1 as f32 / scale))
                        .into_any_element(),
                    None => fitted(image.clone()),
                }
            }
            (None, State::Failed(error), _) => status(error.clone(), theme.error_text),
            (None, _, Some(image)) => fitted(image),
            (None, _, None) => status("Developing\u{2026}".into(), theme.ink_muted),
        };
        let canvas = div()
            .id("editor-canvas")
            .role(Role::Image)
            .aria_label(format!("{}, editing", editor.photo.name))
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(theme.base)
            // Pinned to the canvas, as Preview's layer is: in flow, the image sizes its
            // height from its width and draws larger than the canvas, cut off below.
            .child(div().absolute().inset_0().child(body))
            .child(self.editor_header(cx));
        div()
            .id("editor")
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                this.drag_slider(event, window, cx)
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.end_slider_drag(cx)),
            )
            .child(canvas)
            .child(self.editor_panel(cx))
            .into_any_element()
    }

    /// The image Preview showed for the photo being edited, else its grid tile.
    fn editor_standin(&mut self) -> Option<Arc<RenderImage>> {
        let index = self.editor.as_ref()?.index;
        match &self.preview {
            Preview::Ready(shown, pixels) if *shown == index => Some(pixels.image.clone()),
            _ => match self.tiles.as_mut()?.tile(index) {
                Tile::Ready(pixels) => Some(pixels.image.clone()),
                _ => None,
            },
        }
    }

    /// Done and the file name, centred over the canvas as Preview's header is.
    fn editor_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ink = self.theme.ink;
        let name = self
            .editor
            .as_ref()
            .map(|editor| editor.photo.name.clone())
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
                        floating(div().id("editor-done"), &self.theme)
                            .role(Role::Button)
                            .aria_label("Done editing")
                            .size(px(HEADER_HEIGHT))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .cursor_pointer()
                            .on_click(
                                cx.listener(|this, _, window, cx| this.leave_editor(window, cx)),
                            )
                            .child(icon("chevron_left", 22.0, ink)),
                    )
                    .child(
                        floating(div().id("editor-filename"), &self.theme)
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
                    // Balances Done, so the name sits at the canvas's centre.
                    .child(div().size(px(HEADER_HEIGHT)).flex_none()),
            )
    }
}

/// Where a frame sits, in device pixels, to be drawn 1:1 centred on the canvas: only a
/// frame developed for this canvas (its long side fills it, to within rounding).
/// `None` for one that must be scaled: a drag frame, or one from before a resize.
pub(crate) fn placement(frame: (u32, u32), canvas: (u32, u32)) -> Option<(i32, i32)> {
    const SLACK: i64 = 2;
    let (fw, fh) = (i64::from(frame.0), i64::from(frame.1));
    let (cw, ch) = (i64::from(canvas.0), i64::from(canvas.1));
    let inside = fw <= cw + SLACK && fh <= ch + SLACK;
    let fills = fw >= cw - SLACK || fh >= ch - SLACK;
    (fw > 0 && fh > 0 && inside && fills).then(|| (((cw - fw) / 2) as i32, ((ch - fh) / 2) as i32))
}

fn status(text: gpui::SharedString, colour: gpui::Hsla) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .text_color(colour)
        .child(text)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::placement;

    #[test]
    fn a_frame_for_this_canvas_is_centred_on_whole_pixels() {
        assert_eq!(placement((1813, 1360), (2260, 1360)), Some((223, 0)));
        assert_eq!(placement((2260, 1692), (2260, 1360)), None, "too tall");
        assert_eq!(
            placement((906, 680), (2260, 1360)),
            None,
            "a half-size drag frame"
        );
        assert_eq!(placement((1814, 1361), (2260, 1360)), Some((223, 0)));
    }
}
