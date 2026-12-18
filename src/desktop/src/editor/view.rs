//! The editor screen, laid out as the Mac editor: the photo developed live on the
//! canvas, with the filmstrip rail on the left, the floating header across the top,
//! and the adjustments panel and tool dock floating on the right. The photo fits the
//! room the rail, the header and the controls leave. Opened by Preview's pencil; Back
//! or Esc returns to Preview.
use std::sync::Arc;

use futures::StreamExt;
use gpui::{
    accesskit::Role, div, img, prelude::*, px, AnyElement, Context, ImageSource, MouseMoveEvent,
    RenderImage, Window,
};

use super::{
    canvas::Pixels, pointer::pointer_layer, render::Delivered, room::canvas_room, Closing, Editor,
    Event, Opened, State,
};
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
            if let Some(index) = self.selection.cursor() {
                self.develop_preview(index, window, cx);
            }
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
            free(
                window,
                editor
                    .shown
                    .take()
                    .and_then(|shown| shown.pixels.into_image())
                    .into_iter()
                    .chain(editor.detail.release())
                    .chain(editor.masks.release_coverage()),
            );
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
            self.renew_tiles(&editor.photo);
            free(
                window,
                editor
                    .shown
                    .take()
                    .and_then(|shown| shown.pixels.into_image())
                    .into_iter()
                    .chain(editor.detail.release())
                    .chain(editor.masks.release_coverage()),
            );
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
            Event::WhiteBalanceSampled(sampled) => editor.adopt_sample(*sampled),
            Event::RangeSampled(sampled) => editor.adopt_range_sample(*sampled),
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
        let viewport = window.viewport_size();
        let scale = window.scale_factor();
        let cropping = self.editor.as_ref().is_some_and(|editor| editor.cropping());
        let info = if self.viewer.info_open {
            crate::info_panel::PANEL_WIDTH
        } else {
            0.0
        };
        let room = canvas_room(
            (f32::from(viewport.width), f32::from(viewport.height)),
            info,
            self.rail_reach(),
            cropping,
        );
        // Outside the crop tool the canvas is the whole window: a zoomed photo may
        // cover what the fitted one leaves clear.
        let canvas_width = if cropping {
            room.width
        } else {
            f32::from(viewport.width)
        };
        let crop_layer = self.crop_layer(
            raw_core::canvas::Size::new(f64::from(room.width), f64::from(room.height)),
            cx,
        );
        let zoomed = self.editor_zoom_frame(room, window, cx);
        let detail = self.editor_detail(window, cx);
        let mask_tint = self.mask_coverage(window, cx);
        let pick = self.pick_cursor();
        let Some(editor) = self.editor.as_mut() else {
            return div().into_any_element();
        };
        // Zoomed, the photo's box is its own canvas, placed in the room by the pan.
        let (canvas_px, offset, develop_px) = match zoomed {
            Some((placed, develop)) => (placed.canvas, placed.offset, develop),
            None => (room.pixels(scale), (0.0, 0.0), room.pixels(scale)),
        };
        editor.set_viewport(develop_px);
        let theme = &self.theme;
        let failed = match (&editor.shown, &editor.state) {
            (None, State::Failed(error)) => Some(error.clone()),
            _ => None,
        };
        let body = match (failed, editor.framing(standin.as_ref(), canvas_px)) {
            (Some(error), _) => status(error, theme.error_text),
            (None, Some((pixels, drawn))) => {
                let points = |value: f64| px(value as f32 / scale);
                let inside = (
                    points(drawn.image.x - drawn.clip.x),
                    points(drawn.image.y - drawn.clip.y),
                    points(drawn.image.width),
                    points(drawn.image.height),
                );
                editor.picker.frame = Some(gpui::Bounds::new(
                    gpui::point(
                        px(room.left) + points(drawn.image.x + offset.0),
                        px(room.top) + points(drawn.image.y + offset.1),
                    ),
                    gpui::size(points(drawn.image.width), points(drawn.image.height)),
                ));
                let frame = match pixels {
                    Pixels::Image(image) => {
                        placed(img(ImageSource::Render(image)), inside).into_any_element()
                    }
                    // Its box has the frame's own aspect, so the surface's contain fit
                    // fills it exactly.
                    #[cfg(target_os = "macos")]
                    Pixels::Surface(surface) => placed(div(), inside)
                        .child(surface.element((
                            drawn.image.width.round() as u32,
                            drawn.image.height.round() as u32,
                        )))
                        .into_any_element(),
                };
                div()
                    .absolute()
                    .left(points(drawn.clip.x + offset.0))
                    .top(points(drawn.clip.y + offset.1))
                    .w(points(drawn.clip.width))
                    .h(points(drawn.clip.height))
                    .overflow_hidden()
                    .child(frame)
                    .children(detail.map(|(within, patch)| {
                        let part = (
                            inside.0 + inside.2 * within.x as f32,
                            inside.1 + inside.3 * within.y as f32,
                            inside.2 * within.width as f32,
                            inside.3 * within.height as f32,
                        );
                        placed(img(ImageSource::Render(patch)), part)
                    }))
                    .into_any_element()
            }
            (None, None) => status("Developing\u{2026}".into(), theme.ink_muted),
        };
        // Pinned to its room, as Preview's layer is: in flow, the image sizes its height
        // from its width and draws larger than the canvas, cut off below.
        let canvas = div()
            .id("editor-canvas")
            .role(Role::Image)
            .aria_label(format!("{}, editing", editor.photo.name))
            .absolute()
            .top(px(room.top))
            .left(px(room.left))
            .w(px(canvas_width))
            .h(px(room.height))
            .when_some(pick, |canvas, cursor| canvas.cursor(cursor))
            .child(body)
            .children(crop_layer);
        // The crop tool's handles reach past its room, so only the zoomed photo is cut
        // to it.
        let canvas = if cropping {
            canvas
        } else {
            let badge = self.zoom_badge(window, cx);
            self.editor_zoom_input(canvas.overflow_hidden().child(badge), cx)
        };
        div()
            .id("editor")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(theme.base)
            .child(canvas)
            .children(self.mask_layer(mask_tint, cx))
            .children(self.brush_surface(cx))
            .children(self.heal_layer(cx))
            .child(rail)
            .child(self.editor_controls(cx))
            .child(self.editor_header(cx))
            .children(self.export_sheet(window, cx))
            .children(self.presets_sheet(window, cx))
            .children(self.scopes_panel(cx))
            .children(self.white_balance_menu(cx))
            .children(self.demosaic_menu(cx))
            .children(self.lens_menu(cx))
            .children(self.lens_import_dialog(window, cx))
            .child(pointer_layer(
                cx.weak_entity(),
                Self::follow_pointer,
                |this, window, cx| {
                    this.release_pointer(cx);
                    this.end_editor_pan(window, cx);
                },
            ))
            .into_any_element()
    }

    fn follow_pointer(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.drag_slider(event, window, cx);
        self.drag_mask(event, window, cx);
        self.drag_heal(event, cx);
        self.drag_crop(event, cx);
        self.pan_editor(event, window, cx);
    }

    fn release_pointer(&mut self, cx: &mut Context<Self>) {
        self.end_slider_drag(cx);
        self.release_mask(cx);
        self.release_heal(cx);
        self.release_crop_gesture(cx);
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

/// `element` pinned at `(left, top, width, height)` inside its parent.
fn placed<E: Styled>(
    element: E,
    (left, top, width, height): (gpui::Pixels, gpui::Pixels, gpui::Pixels, gpui::Pixels),
) -> E {
    element.absolute().left(left).top(top).w(width).h(height)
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
