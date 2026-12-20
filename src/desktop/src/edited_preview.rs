//! Preview of an edited photo: the camera's own preview shows at once, then the photo
//! developed with its saved adjustments takes its place, as the Mac's rendered preview
//! does. Zooming in reads the same develop at full size.
use std::sync::atomic::AtomicBool;

use gpui::{Context, Window};
use image::RgbImage;
use raw_core::{
    export::{ExportFormat, ExportOptions},
    pipeline::ExportPixels,
    types::AdjustmentModel,
    view::encode::TargetPrimaries,
};

use crate::{
    app::{free, Browser, Preview},
    editor::canvas::Source,
    export,
    library::Photo,
    pixels,
};

/// `photo` under its saved adjustments, upright, no longer than `long_edge`.
pub(crate) fn developed(photo: &Photo, long_edge: u32) -> Result<RgbImage, String> {
    developed_under(photo, &export::saved(photo)?, long_edge)
}

pub(crate) fn developed_under(
    photo: &Photo,
    model: &AdjustmentModel,
    long_edge: u32,
) -> Result<RgbImage, String> {
    let source = Source::open(photo)?;
    let options = ExportOptions {
        format: ExportFormat::Png,
        quality: export::DEFAULT_QUALITY,
        target: TargetPrimaries::Srgb,
        max_long_edge: (long_edge != u32::MAX).then_some(long_edge),
    };
    let never = AtomicBool::new(false);
    let (width, height, pixels) = export::rendered(&source, model, &options, &never)?;
    let ExportPixels::Eight(rgb) = pixels else {
        return Err("The develop came back deeper than a preview shows".to_owned());
    };
    RgbImage::from_raw(width, height, rgb).ok_or_else(|| "malformed develop".to_owned())
}

impl Browser {
    /// Whether Preview shows `index` developed rather than as the camera rendered it.
    pub(crate) fn shows_edit(&self, index: usize) -> bool {
        self.culling
            .get(index)
            .is_some_and(|culling| culling.edited)
    }

    /// The grid tiles of every photo sharing `photo`'s sidecar load again.
    pub(crate) fn renew_tiles(&mut self, photo: &Photo) {
        let sidecar = photo.sidecar_target();
        let backed = sidecar.map_or_else(Vec::new, |sidecar| self.backed_by(&sidecar).to_vec());
        if let Some(tiles) = self.tiles.as_mut() {
            backed.into_iter().for_each(|index| tiles.renew(index));
        }
        // Whatever Preview read ahead may show the edits this replaces.
        let ahead = self.viewer.ahead.forget();
        self.viewer.released.extend(ahead);
    }

    /// Develops the photo Preview is on when it has edits, and shows that in place of
    /// what is up. Whatever was read at full size for zooming is read again.
    pub(crate) fn develop_preview(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.read_ahead(index, window, cx);
        self.viewer.developing = None;
        self.viewer.zoom.forget_full();
        let was_developed = self
            .viewer
            .developed
            .take()
            .is_some_and(|(developed, _)| developed == index);
        let Some(photo) = self.photos.get(index).filter(|_| self.shows_edit(index)) else {
            if was_developed {
                self.load_preview(index, window, cx);
            }
            return;
        };
        let photo = photo.clone();
        let viewport = window.viewport_size();
        let edge = f32::from(viewport.width.max(viewport.height)) * window.scale_factor();
        let produced = cx.background_executor().spawn(async move {
            let model = export::saved(&photo)?;
            let rgb = developed_under(&photo, &model, pixels::display_tier(edge))?;
            Ok::<_, String>((pixels::gpu_ready(rgb), model.crop))
        });
        self.viewer.developing = Some(cx.spawn_in(window, async move |this, cx| {
            let produced = produced.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let (pixels, crop) = match produced {
                    Ok(developed) => developed,
                    Err(error) => {
                        crate::diag::log(format!("preview: develop failed: {error}"));
                        return;
                    }
                };
                let shown = matches!(&this.preview, Preview::Ready(shown, _) if *shown == index);
                if !shown || this.selection.cursor() != Some(index) {
                    free(window, [pixels.image]);
                    return;
                }
                let previous = std::mem::replace(&mut this.preview, Preview::Ready(index, pixels));
                if let Preview::Ready(_, previous) = previous {
                    free(window, [previous.image]);
                }
                this.viewer.developed = Some((index, crop));
                this.refresh_zoom_detail(window, cx);
                cx.notify();
            });
        }));
    }
}
