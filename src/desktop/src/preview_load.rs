//! Loading Preview's photo, and reading its neighbours' ahead (#6777). A swipe draws the
//! next photo from the very image Preview will show for it, edits and crop developed, and
//! turning to it shows that same image, so the photo keeps its shape and size from the
//! swipe's first frame to its last instead of growing from the grid's tile.
use std::sync::PoisonError;

use gpui::{Context, Task, Window};
use raw_core::types::Crop;

use crate::{
    actions::next_position,
    app::{free, Browser, Preview},
    edited_preview, export,
    grid_thumbs::DEVELOPING,
    library::Photo,
    pixels::{self, Pixels},
};

/// A photo's Preview image, read before Preview turns to it.
pub(crate) struct Ahead {
    pub index: usize,
    pub pixels: Pixels,
    /// The develop's crop when the image is the photo developed under its edits.
    pub crop: Option<Crop>,
}

/// The previous and next photos' images, and the read still bringing them.
#[derive(Default)]
pub struct ReadAhead {
    pub ready: Vec<Ahead>,
    reading: Option<Task<()>>,
}

impl ReadAhead {
    /// Gives up every image read ahead, for the caller to free.
    pub(crate) fn forget(&mut self) -> impl Iterator<Item = std::sync::Arc<gpui::RenderImage>> {
        self.reading = None;
        std::mem::take(&mut self.ready)
            .into_iter()
            .map(|ahead| ahead.pixels.image)
    }

    pub(crate) fn image(&self, index: usize) -> Option<&Pixels> {
        self.ready
            .iter()
            .find(|ahead| ahead.index == index)
            .map(|ahead| &ahead.pixels)
    }
}

/// The long edge Preview reads its photo at for this window.
fn preview_edge(window: &Window) -> u32 {
    let viewport = window.viewport_size();
    pixels::display_tier(f32::from(viewport.width.max(viewport.height)) * window.scale_factor())
}

/// `photo` as Preview shows it once settled: developed when it shows edited.
fn read(photo: &Photo, edited: bool, edge: u32) -> Result<(Pixels, Option<Crop>), String> {
    let developed = edited
        .then(|| {
            let model = export::saved(photo)?;
            // A develop holds a whole decoded RAW: it takes its turn with the grid's.
            let _turn = DEVELOPING.lock().unwrap_or_else(PoisonError::into_inner);
            edited_preview::developed_under(photo, &model, edge).map(|rgb| (rgb, model.crop))
        })
        .and_then(Result::ok);
    match developed {
        Some((rgb, crop)) => Ok((pixels::gpu_ready(rgb), Some(crop))),
        None => pixels::produce(photo, edge).map(|pixels| (pixels, None)),
    }
}

impl Browser {
    /// The photo `delta` steps from `index` in the grid's order, without wrapping.
    pub(crate) fn neighbour(&self, index: usize, delta: isize) -> Option<usize> {
        let position = self.shown.iter().position(|shown| *shown == index);
        next_position(&self.shown, Some(index), delta, false)
            .filter(|next| Some(*next) != position)
            .and_then(|next| self.shown.get(next).copied())
    }

    pub(crate) fn load_preview(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(photo) = self.photos.get(index).cloned() else {
            return;
        };
        let outgoing = std::mem::replace(&mut self.preview, Preview::Loading(index));
        self.keep_ahead(outgoing, index, window);
        self.load_info(index, cx);
        let ahead = self
            .viewer
            .ahead
            .ready
            .iter()
            .position(|a| a.index == index);
        if let Some(ahead) = ahead.map(|at| self.viewer.ahead.ready.swap_remove(at)) {
            self.preview_task = None;
            self.preview = Preview::Ready(index, ahead.pixels);
            match ahead.crop {
                Some(crop) => {
                    self.viewer.developing = None;
                    self.viewer.developed = Some((index, crop));
                    self.read_ahead(index, window, cx);
                }
                None => self.develop_preview(index, window, cx),
            }
            cx.notify();
            return;
        }
        let edge = preview_edge(window);
        let produced = cx
            .background_executor()
            .spawn(async move { pixels::produce(&photo, edge) });
        self.preview_task = Some(cx.spawn_in(window, async move |this, cx| {
            let produced = produced.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.selection.cursor() != Some(index) {
                    if let Ok(pixels) = produced {
                        free(window, [pixels.image]);
                    }
                    return;
                }
                this.preview = match produced {
                    Ok(pixels) => Preview::Ready(index, pixels),
                    Err(error) => Preview::Failed(index, error.into()),
                };
                this.develop_preview(index, window, cx);
                cx.notify();
            });
        }));
    }

    /// The photo Preview leaves stays read when it sits beside the one it turns to, so a
    /// swipe back finds it; an edited photo only once its develop has arrived.
    fn keep_ahead(&mut self, outgoing: Preview, index: usize, window: &mut Window) {
        let developed = self.viewer.developed.take();
        let Preview::Ready(left, pixels) = outgoing else {
            return;
        };
        let crop = developed
            .filter(|(shown, _)| *shown == left)
            .map(|(_, crop)| crop);
        let beside = left != index
            && (self.neighbour(index, -1) == Some(left) || self.neighbour(index, 1) == Some(left));
        let settled = crop.is_some() || !self.shows_edit(left);
        if !(beside && settled) || self.viewer.ahead.image(left).is_some() {
            free(window, [pixels.image]);
            return;
        }
        self.viewer.ahead.ready.push(Ahead {
            index: left,
            pixels,
            crop,
        });
    }

    /// Reads the photos either side of `index` in the background, one at a time, and lets
    /// go of any image read for photos no longer beside it.
    pub(crate) fn read_ahead(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let beside: Vec<usize> = [1, -1]
            .into_iter()
            .filter_map(|delta| self.neighbour(index, delta))
            .collect();
        let (kept, dropped): (Vec<Ahead>, Vec<Ahead>) =
            std::mem::take(&mut self.viewer.ahead.ready)
                .into_iter()
                .partition(|ahead| beside.contains(&ahead.index));
        free(window, dropped.into_iter().map(|ahead| ahead.pixels.image));
        self.viewer.ahead.ready = kept;
        let wanted: Vec<(usize, Photo, bool)> = beside
            .into_iter()
            .filter(|at| self.viewer.ahead.image(*at).is_none())
            .filter_map(|at| Some((at, self.photos.get(at)?.clone(), self.shows_edit(at))))
            .collect();
        if wanted.is_empty() {
            self.viewer.ahead.reading = None;
            return;
        }
        let edge = preview_edge(window);
        self.viewer.ahead.reading = Some(cx.spawn_in(window, async move |this, cx| {
            for (at, photo, edited) in wanted {
                let produced = cx
                    .background_executor()
                    .spawn(async move { read(&photo, edited, edge) })
                    .await;
                let _ = this.update_in(cx, |this, window, cx| {
                    this.arrived(index, at, produced, window, cx)
                });
            }
        }));
    }

    fn arrived(
        &mut self,
        from: usize,
        at: usize,
        produced: Result<(Pixels, Option<Crop>), String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (pixels, crop) = match produced {
            Ok(produced) => produced,
            Err(error) => {
                crate::diag::log(format!("preview: reading ahead failed: {error}"));
                return;
            }
        };
        let current =
            self.selection.cursor() == Some(from) && self.viewer.ahead.image(at).is_none();
        if !current {
            free(window, [pixels.image]);
            return;
        }
        self.viewer.ahead.ready.push(Ahead {
            index: at,
            pixels,
            crop,
        });
        cx.notify();
    }
}
