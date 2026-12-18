//! Merge to Panorama… from the selection bar, as the Mac's merge sheet: how the frames are
//! kept, aligned and laid out, then one long stitch off the main thread that reports its
//! stage. A preview built from the frames' proxies shows the result first, and the merge
//! starts from the fit that preview solved. The sheet turns into the file written, or
//! into why nothing was.
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

use gpui::{
    accesskit::Role, div, prelude::*, px, AnyElement, Context, RenderImage, SharedString, Task,
    Window,
};
use maple_pano::{
    ba::RetentionPolicy,
    seam::SeamRegion,
    stitch::{SolvedAlignment, StrategyRequest},
};

mod seams;

use crate::{
    app::{free, Browser, Mode},
    finder,
    overlays::{self, Dialog},
    panorama::{frames, preview, stitch, Choices, Previewed, MINIMUM_FRAMES, STAGES},
    theme,
};

pub(crate) const LABEL: &str = "Merge to Panorama\u{2026}";
const STACK: usize = 64 * 1024 * 1024;
const TICK: Duration = Duration::from_millis(200);
/// The room the preview is fitted into.
const PREVIEW_BOX: (f32, f32) = (384.0, 192.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Job {
    Preview,
    Merge,
}

enum Outcome {
    Previewed(Box<Result<Previewed, String>>),
    Merged(Result<PathBuf, String>),
}

struct Shown {
    image: Arc<RenderImage>,
    size: (u32, u32),
    full: (u32, u32),
    /// Whether the frames were laid out as a mosaic.
    tile: bool,
    /// The choices and seam regions this preview was built with.
    choices: Choices,
    regions: Vec<SeamRegion>,
}

pub(crate) struct Merging {
    frames: Vec<PathBuf>,
    choices: Choices,
    cancel: Arc<AtomicBool>,
    /// The stage in the high half and its thousandths done in the low half.
    reached: Arc<AtomicU64>,
    running: Option<(Job, Task<()>)>,
    preview: Option<Shown>,
    /// How the last preview fitted the frames together.
    alignment: Option<Arc<SolvedAlignment>>,
    /// Why the last preview could not be built.
    refused: Option<String>,
    seams: seams::Seams,
    result: Option<Result<PathBuf, String>>,
}

impl Merging {
    pub(crate) fn busy(&self) -> bool {
        self.running.is_some()
    }
}

fn fitted((width, height): (u32, u32)) -> (f32, f32) {
    let (width, height) = (width.max(1) as f32, height.max(1) as f32);
    let scale = (PREVIEW_BOX.0 / width).min(PREVIEW_BOX.1 / height);
    (width * scale, height * scale)
}

fn packed(stage: u32, fraction: f32) -> u64 {
    let thousandths = (fraction.clamp(0.0, 1.0) * 1000.0) as u64;
    (u64::from(stage) << 32) | thousandths
}

fn progress(reached: u64, stopping: bool) -> String {
    if stopping {
        return "Stopping\u{2026}".to_owned();
    }
    let stage = STAGES.get((reached >> 32) as usize).unwrap_or(&"Working");
    format!("{stage} {}%", (reached & 0xFFFF_FFFF) / 10)
}

fn outlook(shown: &Shown, choices: Choices, regions: &[SeamRegion]) -> String {
    if shown.choices != choices {
        "The options changed since this preview was built.".to_owned()
    } else if shown.regions != regions {
        "The seam regions changed since this preview was built.".to_owned()
    } else {
        format!(
            "The merged panorama will be about {} \u{00d7} {} pixels.",
            shown.full.0, shown.full.1
        )
    }
}

fn summary(frames: usize) -> String {
    format!(
        "{frames} RAW frames, merged in file-name order. This can take several minutes. \
         The panorama is saved beside the first frame."
    )
}

impl Browser {
    fn checked_frames(&self) -> Vec<PathBuf> {
        frames(
            self.shown
                .iter()
                .copied()
                .filter(|&index| self.selection.contains(index))
                .filter_map(|index| self.photos.get(index)),
        )
    }

    pub(crate) fn can_merge_panorama(&self) -> bool {
        self.checked_frames().len() >= MINIMUM_FRAMES
    }

    pub(crate) fn begin_panorama(&mut self, cx: &mut Context<Self>) {
        let frames = self.checked_frames();
        let menu = &self.grid_menu;
        if frames.len() < MINIMUM_FRAMES || menu.changing_files() || menu.asking() {
            return;
        }
        self.grid_menu.panorama = Some(Merging {
            frames,
            choices: Choices::default(),
            cancel: Arc::new(AtomicBool::new(false)),
            reached: Arc::new(AtomicU64::new(0)),
            running: None,
            preview: None,
            alignment: None,
            refused: None,
            seams: seams::Seams::new(&self.theme, cx),
            result: None,
        });
        cx.notify();
    }

    /// Escape stops a running merge, and otherwise closes the sheet. True when it was up.
    pub(crate) fn stop_panorama(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(merging) = self.grid_menu.panorama.as_ref() else {
            return false;
        };
        if merging.busy() {
            merging.cancel.store(true, Ordering::Release);
        } else {
            let closed = self.grid_menu.panorama.take();
            free(window, closed.and_then(|it| it.preview).map(|it| it.image));
            window.focus(&self.focus, cx);
        }
        cx.notify();
        true
    }

    /// Takes a finished preview: its picture replaces the one shown, and the merge will
    /// start from its fit. A cancelled one leaves the sheet as it was.
    fn adopt_preview(
        &mut self,
        built: Result<Previewed, String>,
        (choices, regions): (Choices, Vec<SeamRegion>),
        window: &mut Window,
    ) {
        let Some(merging) = self.grid_menu.panorama.as_mut() else {
            return;
        };
        let cancelled = merging.cancel.load(Ordering::Acquire);
        let built = match built {
            Ok(built) => built,
            Err(error) => {
                merging.refused = (!cancelled).then_some(error);
                return;
            }
        };
        let image = image::RgbaImage::from_raw(built.size.0, built.size.1, built.bgra)
            .map(|buffer| Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])));
        let Some(image) = image else {
            merging.refused = Some("The preview could not be shown".to_owned());
            return;
        };
        merging.alignment = Some(Arc::new(built.alignment));
        merging.seams.follow_preview(built.size);
        let previous = merging.preview.replace(Shown {
            image,
            size: built.size,
            full: built.full,
            tile: built.tile,
            choices,
            regions,
        });
        free(window, previous.map(|it| it.image));
        self.announce("Panorama preview ready".to_owned());
    }

    fn run_panorama(&mut self, job: Job, window: &mut Window, cx: &mut Context<Self>) {
        let Some(merging) = self.grid_menu.panorama.as_mut().filter(|it| !it.busy()) else {
            return;
        };
        merging.cancel.store(false, Ordering::Release);
        merging.reached.store(0, Ordering::Release);
        merging.refused = None;
        let (frames, choices) = (merging.frames.clone(), merging.choices);
        let (cancel, reached) = (merging.cancel.clone(), merging.reached.clone());
        let offered = merging.alignment.clone();
        let seams = merging.seams.request();
        let regions = merging.seams.regions().to_vec();
        let (send, mut done) = futures::channel::oneshot::channel();
        // The solver recurses deeper than a pool thread's stack allows.
        let spawned = std::thread::Builder::new()
            .name("panorama".into())
            .stack_size(STACK)
            .spawn(move || {
                let report =
                    |stage, fraction| reached.store(packed(stage, fraction), Ordering::Release);
                let offered = offered.as_deref();
                let _ = send.send(match job {
                    Job::Preview => Outcome::Previewed(Box::new(preview(
                        &frames, choices, seams, offered, report, &cancel,
                    ))),
                    Job::Merge => {
                        Outcome::Merged(stitch(&frames, choices, seams, offered, report, &cancel))
                    }
                });
            });
        if let Err(error) = spawned {
            if let Some(merging) = self.grid_menu.panorama.as_mut() {
                merging.result = Some(Err(error.to_string()));
            }
            cx.notify();
            return;
        }
        let running = cx.spawn_in(window, async move |this, cx| {
            let result = loop {
                cx.background_executor().timer(TICK).await;
                match done.try_recv() {
                    Ok(Some(result)) => break result,
                    Ok(None) => {
                        let _ = this.update(cx, |_, cx| cx.notify());
                    }
                    Err(_) => {
                        break Outcome::Merged(Err("The merge stopped unexpectedly".to_owned()))
                    }
                }
            };
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(merging) = this.grid_menu.panorama.as_mut() {
                    merging.running = None;
                }
                let result = match result {
                    Outcome::Merged(result) => result,
                    Outcome::Previewed(built) => {
                        this.adopt_preview(*built, (choices, regions), window);
                        cx.notify();
                        return;
                    }
                };
                let folder = result
                    .as_ref()
                    .ok()
                    .and_then(|written| written.parent().map(PathBuf::from));
                this.announce(match &result {
                    Ok(written) => {
                        let name = written.file_name().unwrap_or_default().to_string_lossy();
                        format!("Panorama saved as {name}")
                    }
                    Err(error) => format!("The panorama was not made: {error}"),
                });
                if let Some(merging) = this.grid_menu.panorama.as_mut() {
                    merging.result = Some(result);
                }
                if let Some(folder) = folder.filter(|folder| {
                    this.folder.as_ref() == Some(folder) && this.mode != Mode::Edit
                }) {
                    this.open(&folder, window, cx);
                }
                cx.notify();
            });
        });
        if let Some(merging) = self.grid_menu.panorama.as_mut() {
            merging.running = Some((job, running));
        }
        cx.notify();
    }

    fn set_panorama(&mut self, change: impl FnOnce(&mut Choices), cx: &mut Context<Self>) {
        if let Some(merging) = self.grid_menu.panorama.as_mut().filter(|it| !it.busy()) {
            let before = merging.choices;
            change(&mut merging.choices);
            if merging.choices != before {
                merging.seams.clear();
            }
        }
        cx.notify();
    }

    pub(crate) fn panorama_sheet(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let merging = self.grid_menu.panorama.as_ref()?;
        let theme = &self.theme;
        let muted = theme.ink_muted;
        if let Some(result) = merging.result.as_ref() {
            return Some(self.panorama_result(result, window, cx));
        }
        let group = |label: &'static str, chips: Vec<gpui::Stateful<gpui::Div>>| {
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(div().text_size(px(12.0)).text_color(muted).child(label))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(theme::space(1)))
                        .children(chips),
                )
        };
        let choices = merging.choices;
        let retention = [
            (RetentionPolicy::KeepAlignable, "Keep weaker frames"),
            (RetentionPolicy::Strict, "Drop frames that align poorly"),
        ]
        .map(|(policy, label)| {
            overlays::chip(label, choices.retention == policy, theme)
                .aria_selected(choices.retention == policy)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_panorama(|choices| choices.retention = policy, cx);
                }))
        })
        .into();
        let alignment = [(true, "Mesh"), (false, "Off")]
            .map(|(mesh, label)| {
                overlays::chip(label, choices.local_align == mesh, theme)
                    .aria_selected(choices.local_align == mesh)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_panorama(|choices| choices.local_align = mesh, cx);
                    }))
            })
            .into();
        let strategy = [
            (StrategyRequest::Auto, "Auto"),
            (StrategyRequest::Rotation, "Rotation (tripod pan)"),
            (StrategyRequest::Tile, "Tile (translated mosaic)"),
        ]
        .map(|(strategy, label)| {
            overlays::chip(label, choices.strategy == strategy, theme)
                .aria_selected(choices.strategy == strategy)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_panorama(|choices| choices.strategy = strategy, cx);
                }))
        })
        .into();
        let busy = merging.busy();
        let previewing = matches!(merging.running, Some((Job::Preview, _)));
        let shown = merging
            .preview
            .is_some()
            .then(|| self.seam_preview(merging, cx));
        let regions = self.seam_section(merging, cx);
        let refused = merging.refused.clone().map(|error| {
            div()
                .text_size(px(12.0))
                .text_color(theme.error_text)
                .child(format!("No preview: {error}"))
        });
        let build = (!busy).then(|| {
            let label = if merging.preview.is_some() {
                "Refresh Preview"
            } else {
                "Build Preview"
            };
            div()
                .flex()
                .child(overlays::chip(label, false, theme).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.run_panorama(Job::Preview, window, cx);
                    },
                )))
        });
        let stopping = merging.cancel.load(Ordering::Acquire);
        let reached = merging.reached.load(Ordering::Acquire);
        let form = div()
            .flex()
            .flex_col()
            .gap(px(theme::space(2)))
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(muted)
                    .child(summary(merging.frames.len())),
            )
            .child(group("Frame retention", retention))
            .child(group("Local alignment", alignment))
            .child(group("Strategy", strategy))
            .children(shown)
            .children(refused)
            .children(build)
            .child(regions)
            .children(busy.then(|| {
                let line = progress(reached, stopping);
                div()
                    .id("panorama-progress")
                    .role(Role::Status)
                    .text_size(px(13.0))
                    .child(if previewing && !stopping {
                        format!("Preview: {line}")
                    } else {
                        line
                    })
            }))
            .into_any_element();
        let asked = Dialog {
            title: "Merge to Panorama".into(),
            message: SharedString::default(),
            field: Some(form),
            action: match merging.running {
                Some((Job::Preview, _)) => "Previewing\u{2026}",
                Some((Job::Merge, _)) => "Merging\u{2026}",
                None => "Merge",
            }
            .into(),
            destructive: false,
            enabled: !busy,
        };
        let browser = cx.entity().downgrade();
        let cancel = {
            let browser = browser.clone();
            move |window: &mut Window, cx: &mut gpui::App| {
                let _ = browser.update(cx, |this, cx| {
                    this.stop_panorama(window, cx);
                });
            }
        };
        Some(
            overlays::dialog(asked, theme, window, cancel, move |window, cx| {
                let _ = browser.update(cx, |this, cx| this.run_panorama(Job::Merge, window, cx));
            })
            .into_any_element(),
        )
    }

    fn panorama_result(
        &self,
        result: &Result<PathBuf, String>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        let (title, line) = match result {
            Ok(written) => (
                "Panorama Saved",
                written
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            ),
            Err(error) => ("Panorama Not Merged", error.clone()),
        };
        let reveal = result.as_ref().ok().cloned().map(|written| {
            let shown: overlays::Chosen =
                Box::new(move |_, _, cx| finder::reveal(std::slice::from_ref(&written), cx));
            overlays::sheet_button(finder::REVEAL_LABEL, theme, shown)
        });
        let done: overlays::Chosen = Box::new(cx.listener(|this, _, window, cx| {
            this.stop_panorama(window, cx);
        }));
        let rows = [reveal, Some(overlays::sheet_button("Done", theme, done))];
        overlays::sheet(
            title.into(),
            line.into(),
            rows.into_iter().flatten().collect(),
            theme,
            window,
        )
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{fitted, packed, progress};

    #[test]
    fn a_preview_fits_its_box_whatever_its_shape() {
        assert_eq!(fitted((2048, 512)), (384.0, 96.0));
        assert_eq!(fitted((1000, 2000)), (96.0, 192.0));
        assert_eq!(fitted((0, 0)), (192.0, 192.0));
    }

    #[test]
    fn progress_names_the_stage_and_its_whole_percent() {
        assert_eq!(progress(packed(0, 0.0), false), "Reading frames 0%");
        assert_eq!(progress(packed(2, 0.426), false), "Matching frames 42%");
        assert_eq!(progress(packed(5, 1.7), false), "Blending 100%");
        assert_eq!(progress(packed(9, 0.5), false), "Working 50%");
        assert_eq!(progress(packed(3, 0.5), true), "Stopping\u{2026}");
    }
}
