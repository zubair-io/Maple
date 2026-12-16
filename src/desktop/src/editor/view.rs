//! The editor screen, laid out as the Mac editor: the photo developed live on the
//! canvas, with the filmstrip rail on the left, the floating header across the top,
//! and the adjustments panel and tool dock floating on the right. The photo fits the
//! room the rail and the controls leave. Opened by Preview's pencil; Back or Esc
//! returns to Preview.
use std::sync::Arc;

use futures::StreamExt;
use gpui::{
    accesskit::Role, div, img, prelude::*, px, AnyElement, Context, ImageSource, MouseButton,
    MouseMoveEvent, ObjectFit, RenderImage, Window,
};

use super::{chrome::controls_width, render::Delivered, Closing, Editor, Event, Opened, State};
use crate::{
    app::{free, Browser, Mode, Preview},
    diag,
    tiles::Tile,
};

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
        editor.events = Some(send.clone());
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

    /// Saves the last edit and returns to Preview; stays in the editor, showing why, if
    /// the save fails.
    pub(crate) fn leave_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let closed = self.close_editor(window);
        if closed {
            self.return_to_preview(cx);
        }
        cx.notify();
        closed
    }

    /// Returns to Preview without saving, after a save failed.
    pub(crate) fn discard_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mut editor) = self.editor.take() {
            diag::log(format!(
                "editor: {}: left without saving",
                editor.photo.name
            ));
            free(window, editor.shown.take().map(|(image, _)| image));
        }
        self.return_to_preview(cx);
        cx.notify();
    }

    /// The filmstrip may have moved the editor to another photo, whose camera details
    /// Preview never read while editing: read them, which zoom also needs.
    fn return_to_preview(&mut self, cx: &mut Context<Self>) {
        self.mode = Mode::Preview;
        let cursor = self.selection.cursor();
        let current = self.viewer.info.as_ref().map(|(index, _)| *index);
        if let Some(index) = cursor.filter(|&index| current != Some(index)) {
            self.load_info(index, cx);
        }
    }

    /// False when the last save failed: the editor stays, so the edit isn't lost.
    fn close_editor(&mut self, window: &mut Window) -> bool {
        let Some(editor) = self.editor.as_mut() else {
            return true;
        };
        match editor.close() {
            Closing::Failed(error) => {
                diag::log(format!(
                    "editor: {}: save failed: {error}",
                    editor.photo.name
                ));
                return false;
            }
            Closing::Queued => diag::log("editor: closed with a save still queued"),
            // The editor's task, which hands `Saved` to the window, ends with it.
            Closing::Done(Some((sidecar, edited))) => self.saved_edit(&sidecar, edited),
            Closing::Done(None) => {}
        }
        if let Some(mut editor) = self.editor.take() {
            free(window, editor.shown.take().map(|(image, _)| image));
        }
        true
    }

    /// The rail's choice while editing: the current photo's edits are saved, and the
    /// editor moves to the chosen one, as the Mac's filmstrip does.
    pub(crate) fn edit_other(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .editor
            .as_ref()
            .is_some_and(|editor| editor.index == index)
        {
            return;
        }
        if !self.close_editor(window) {
            cx.notify();
            return;
        }
        self.choose(index, crate::selection::Extend::Replace, window, cx);
        self.edit(window, cx);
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
            Event::Auto(outcome) => editor.adopt_auto(*outcome),
            Event::Saved(saved) => {
                let sidecar = saved.sidecar.clone();
                let adopted = editor.adopt_saved(*saved).map(|()| {
                    editor
                        .session()
                        .is_some_and(|session| session.document.model.has_render_adjustments())
                });
                match adopted {
                    Ok(edited) => self.saved_edit(&sidecar, edited),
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
    fn saved_edit(&mut self, sidecar: &std::path::Path, edited: bool) {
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
        let rail = self.rail(cx);
        let room_left = self.rail_reach();
        let viewport = window.viewport_size();
        let scale = window.scale_factor();
        let room_width = (f32::from(viewport.width) - room_left - controls_width()).max(1.0);
        let crop_layer = self.crop_layer(
            raw_core::canvas::Size::new(
                f64::from(room_width),
                f64::from(f32::from(viewport.height)),
            ),
            cx,
        );
        let Some(editor) = self.editor.as_mut() else {
            return div().into_any_element();
        };
        let canvas_px = (
            (room_width * scale) as u32,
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
        // Pinned to the room the chrome leaves, as Preview's layer is: in flow, the image
        // sizes its height from its width and draws larger than the canvas, cut off below.
        let canvas = div()
            .id("editor-canvas")
            .role(Role::Image)
            .aria_label(format!("{}, editing", editor.photo.name))
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(room_left))
            .w(px(room_width))
            .child(body)
            .children(crop_layer);
        div()
            .id("editor")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(theme.base)
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                this.drag_slider(event, window, cx)
            }))
            .on_mouse_move(
                cx.listener(|this, event: &MouseMoveEvent, _, cx| this.drag_crop(event, cx)),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.end_slider_drag(cx)),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.release_crop_gesture(cx)),
            )
            .child(canvas)
            .child(rail)
            .child(self.editor_controls(cx))
            .child(self.editor_header(cx))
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
