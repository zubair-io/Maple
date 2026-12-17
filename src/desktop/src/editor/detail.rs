//! The sharp part of a photo zoomed to 100 % or closer, as the other apps draw it
//! (docs/zoom.md § "The native-detail patch"): frames develop the whole photo at a
//! bounded size, so once the zoom and the edit rest, the part on screen is developed
//! alone at the photo's own size and drawn over the frame. raw-core's canvas rules pick
//! the part and say when a pan has left it. A RAW patch is developed from the sensor
//! data; a JPEG or TIFF patch from the decoded photo, kept for as long as the editor is
//! open. An edit the patch develop refuses keeps the frame alone.
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use gpui::{Context, RenderImage, Task, Window};
use image::RgbImage;
use maple_gpu_preview::film;
use raw_core::{
    canvas::{
        detail_rect, native_detail_should_render, patch_rect, published_patch_covers,
        CanvasZoomContext, CanvasZoomModel, Rect,
    },
    pipeline::{self, DetailContext, DetailRenderOptions, RawInput, RenderQuality, TileRect},
    types::adjustment::AdjustmentModel,
    view::encode::TargetPrimaries,
};

use super::canvas::Source;
use crate::{
    app::{free, Browser},
    diag, pixels,
};

/// How long the zoom and the edit rest before the patch is developed.
const REST: Duration = Duration::from_millis(150);
/// The most pixels one patch develop may hold, its filter overlap included.
const WORKING_PIXELS: u64 = 16 << 20;
/// The long edge of the develop that measures the whole photo's exposure and Auto fit
/// for its patches.
const ANCHOR_EDGE: u32 = 1536;

type Anchors = Arc<Mutex<Option<(AdjustmentModel, DetailContext)>>>;
type Decoded = Arc<Mutex<Option<pipeline::RasterDetailImage>>>;

#[derive(Default)]
pub struct Detail {
    anchors: Anchors,
    decoded: Decoded,
    shown: Option<Patch>,
    asked: Option<(AdjustmentModel, Rect)>,
    cancel: Arc<AtomicBool>,
    task: Option<Task<()>>,
}

struct Patch {
    model: AdjustmentModel,
    rect: Rect,
    image: Arc<RenderImage>,
}

impl Detail {
    /// Hands back the patch's image, which the window must free.
    pub fn release(&mut self) -> Option<Arc<RenderImage>> {
        self.cancel.store(true, Ordering::Relaxed);
        self.task = None;
        self.asked = None;
        self.shown.take().map(|patch| patch.image)
    }
}

/// The part on screen and the patch to develop for it, in the cropped photo's own
/// pixels. `None` below 100 % and when the whole photo is on screen.
fn wanted(model: &CanvasZoomModel, context: &CanvasZoomContext) -> Option<(Rect, Rect)> {
    let size = context.native_image_size();
    let visible = context
        .canvas_math(model.pixel_scale, model.pan_offset)
        .visible_source_rect();
    if !native_detail_should_render(context.effective_scale(model.pixel_scale), visible, size) {
        return None;
    }
    let patch = patch_rect(visible, size);
    (patch.width >= 1.0 && patch.height >= 1.0).then_some((detail_rect(visible, size), patch))
}

fn tile(patch: Rect) -> TileRect {
    let (width, height) = (patch.width as u32, patch.height as u32);
    TileRect {
        src_x: patch.x as u32,
        src_y: patch.y as u32,
        src_w: width,
        src_h: height,
        out_w: width,
        out_h: height,
    }
}

fn patch(
    developed: raw_core::error::Result<(u32, u32, Vec<u8>)>,
) -> Result<Option<RgbImage>, String> {
    match developed {
        Ok((width, height, rgb)) => RgbImage::from_raw(width, height, rgb)
            .map(Some)
            .ok_or_else(|| "malformed patch".to_owned()),
        Err(raw_core::error::Error::Cancelled) => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

fn develop(
    source: &Source,
    (anchors, decoded): (&Anchors, &Decoded),
    model: &AdjustmentModel,
    rect: Rect,
    cancel: &AtomicBool,
) -> Result<Option<RgbImage>, String> {
    let token = raw_core::CancelToken::new(cancel);
    let (model, film) = film::renderable(model)?;
    let lut = film.as_ref().map(|film| film.lut);
    let Some(raw) = source.raw.as_ref() else {
        let mut decoded = decoded.lock().unwrap_or_else(|held| held.into_inner());
        if decoded.is_none() {
            match pipeline::RasterDetailImage::open(&source.bytes, token) {
                Ok(image) => *decoded = Some(image),
                Err(raw_core::error::Error::Cancelled) => return Ok(None),
                Err(error) => return Err(error.to_string()),
            }
        }
        let Some(image) = decoded.as_ref() else {
            return Ok(None);
        };
        return patch(image.render_tile(&model, tile(rect), lut, WORKING_PIXELS, token));
    };
    let mut anchors = anchors.lock().unwrap_or_else(|held| held.into_inner());
    if anchors
        .as_ref()
        .is_none_or(|(measured, _)| measured != model.as_ref())
    {
        *anchors = None;
        let measured = pipeline::render_detail_base_cancellable(
            raw,
            &model,
            RawInput::Bytes {
                bytes: &source.bytes,
                ext: &source.ext,
            },
            DetailRenderOptions {
                target: TargetPrimaries::Srgb,
                quality: RenderQuality::Preview,
                max_long_edge: ANCHOR_EDGE,
                film_lut: lut,
            },
            token,
        );
        match measured {
            Ok((_, _, _, context)) => *anchors = Some((model.clone().into_owned(), context)),
            Err(raw_core::error::Error::Cancelled) => return Ok(None),
            Err(error) => return Err(error.to_string()),
        }
    }
    let Some((_, context)) = anchors.as_ref() else {
        return Ok(None);
    };
    patch(pipeline::render_detail_tile_cancellable(
        raw,
        context,
        tile(rect),
        lut,
        WORKING_PIXELS,
        token,
    ))
}

impl Browser {
    /// The patch to draw over the zoomed photo, and where: its rect as fractions of the
    /// photo's box. Asks for a new one when the zoom, the pan or the edit has left the
    /// one it holds.
    pub(crate) fn editor_detail(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(Rect, Arc<RenderImage>)> {
        let (rect, image) = self.editor_patch(window, cx)?;
        let size = self.editor.as_ref()?.zoom.context()?.native_image_size();
        let within = Rect {
            x: rect.x / size.width,
            y: rect.y / size.height,
            width: rect.width / size.width,
            height: rect.height / size.height,
        };
        Some((within, image))
    }

    fn editor_patch(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(Rect, Arc<RenderImage>)> {
        let editor = self.editor.as_mut()?;
        let original = editor.showing_original();
        let request = editor.session().and_then(|session| {
            let (zoom, context) = editor.zoom.resting()?;
            let (on_screen, patch) = wanted(&zoom, &context)?;
            Some((
                session.source.clone(),
                session.pictured(original),
                on_screen,
                patch,
            ))
        });
        let detail = &mut editor.detail;
        let Some((source, model, on_screen, rect)) = request else {
            let moving = editor.zoom.resting().is_none();
            if !moving {
                free(window, detail.release());
            }
            return detail
                .shown
                .as_ref()
                .map(|patch| (patch.rect, patch.image.clone()));
        };
        if detail
            .shown
            .as_ref()
            .is_some_and(|patch| patch.model != model)
        {
            free(window, detail.shown.take().map(|patch| patch.image));
        }
        let covered =
            published_patch_covers(detail.shown.as_ref().map(|patch| patch.rect), on_screen);
        let asked = detail
            .asked
            .as_ref()
            .is_some_and(|(for_model, _)| *for_model == model)
            && (covered
                || detail
                    .asked
                    .as_ref()
                    .is_some_and(|(_, for_rect)| *for_rect == rect));
        if !covered && !asked {
            detail.cancel.store(true, Ordering::Relaxed);
            let cancel = Arc::new(AtomicBool::new(false));
            detail.cancel = cancel.clone();
            detail.asked = Some((model.clone(), rect));
            let caches = (detail.anchors.clone(), detail.decoded.clone());
            let executor = cx.background_executor().clone();
            detail.task = Some(cx.spawn_in(window, async move |this, cx| {
                executor.timer(REST).await;
                let key = (model.clone(), rect);
                let developed = executor
                    .spawn(async move {
                        develop(&source, (&caches.0, &caches.1), &model, rect, &cancel)
                    })
                    .await;
                let _ = this.update_in(cx, |this, window, cx| {
                    let Some(detail) = this.editor.as_mut().map(|editor| &mut editor.detail) else {
                        return;
                    };
                    if detail.asked.as_ref() != Some(&key) {
                        return;
                    }
                    match developed {
                        Ok(Some(rgb)) => {
                            let patch = Patch {
                                model: key.0,
                                rect,
                                image: pixels::gpu_ready(rgb).image,
                            };
                            let previous = detail.shown.replace(patch);
                            free(window, previous.map(|patch| patch.image));
                            cx.notify();
                        }
                        Ok(None) => {}
                        Err(error) => diag::log(format!("editor: no sharp patch: {error}")),
                    }
                });
            }));
        }
        detail
            .shown
            .as_ref()
            .map(|patch| (patch.rect, patch.image.clone()))
    }
}

#[cfg(test)]
mod tests {
    use raw_core::canvas::Size;

    use super::*;

    fn context() -> CanvasZoomContext {
        CanvasZoomContext::new(Size::new(1200.0, 800.0), Size::new(6000.0, 4000.0), 1.0)
    }

    #[test]
    fn a_fitted_photo_asks_for_no_patch() {
        assert_eq!(wanted(&CanvasZoomModel::default(), &context()), None);
    }

    #[test]
    fn at_100_percent_the_patch_covers_the_part_on_screen_with_room_to_pan() {
        let context = context();
        let model = CanvasZoomModel::default().zoom_to_scale(1.0, &context);
        let (on_screen, patch) = wanted(&model, &context).expect("a patch at 100 %");
        assert_eq!((on_screen.width, on_screen.height), (1200.0, 800.0));
        assert!(patch.width > 1200.0 && patch.height > 800.0);
        let asked = tile(patch);
        assert_eq!((asked.src_w, asked.src_h), (asked.out_w, asked.out_h));
        assert!(published_patch_covers(Some(patch), on_screen));
    }

    #[test]
    fn a_pan_past_the_patch_leaves_it() {
        let context = context();
        let model = CanvasZoomModel::default().zoom_to_scale(1.0, &context);
        let (_, patch) = wanted(&model, &context).expect("a patch at 100 %");
        let panned = model.wheel_pan(Size::new(900.0, 0.0), &context);
        let (on_screen, _) = wanted(&panned, &context).expect("a patch at 100 %");
        assert!(!published_patch_covers(Some(patch), on_screen));
    }
}
