//! Merge to Panorama… from the selection bar, as the Mac's merge sheet: how the frames are
//! kept, aligned and laid out, then one long stitch off the main thread that reports its
//! stage. The sheet turns into the file written, or into why nothing was.
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

use gpui::{accesskit::Role, div, prelude::*, px, AnyElement, Context, SharedString, Task, Window};
use maple_pano::{ba::RetentionPolicy, stitch::StrategyRequest};

use crate::{
    app::{Browser, Mode},
    finder,
    overlays::{self, Dialog},
    panorama::{frames, stitch, Choices, MINIMUM_FRAMES, STAGES},
    theme,
};

pub(crate) const LABEL: &str = "Merge to Panorama\u{2026}";
const STACK: usize = 64 * 1024 * 1024;
const TICK: Duration = Duration::from_millis(200);

pub(crate) struct Merging {
    frames: Vec<PathBuf>,
    choices: Choices,
    cancel: Arc<AtomicBool>,
    /// The stage in the high half and its thousandths done in the low half.
    reached: Arc<AtomicU64>,
    running: Option<Task<()>>,
    result: Option<Result<PathBuf, String>>,
}

impl Merging {
    pub(crate) fn busy(&self) -> bool {
        self.running.is_some()
    }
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
            self.grid_menu.panorama = None;
            window.focus(&self.focus, cx);
        }
        cx.notify();
        true
    }

    fn run_panorama(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(merging) = self.grid_menu.panorama.as_ref().filter(|it| !it.busy()) else {
            return;
        };
        let (frames, choices) = (merging.frames.clone(), merging.choices);
        let (cancel, reached) = (merging.cancel.clone(), merging.reached.clone());
        let (send, mut done) = futures::channel::oneshot::channel();
        // The solver recurses deeper than a pool thread's stack allows.
        let spawned = std::thread::Builder::new()
            .name("panorama".into())
            .stack_size(STACK)
            .spawn(move || {
                let report =
                    |stage, fraction| reached.store(packed(stage, fraction), Ordering::Release);
                let _ = send.send(stitch(&frames, choices, report, &cancel));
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
                    Err(_) => break Err("The merge stopped unexpectedly".to_owned()),
                }
            };
            let _ = this.update_in(cx, |this, window, cx| {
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
                    merging.running = None;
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
            merging.running = Some(running);
        }
        cx.notify();
    }

    fn set_panorama(&mut self, change: impl FnOnce(&mut Choices), cx: &mut Context<Self>) {
        if let Some(merging) = self.grid_menu.panorama.as_mut().filter(|it| !it.busy()) {
            change(&mut merging.choices);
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
            .children(busy.then(|| {
                div()
                    .id("panorama-progress")
                    .role(Role::Status)
                    .text_size(px(13.0))
                    .child(progress(reached, stopping))
            }))
            .into_any_element();
        let asked = Dialog {
            title: "Merge to Panorama".into(),
            message: SharedString::default(),
            field: Some(form),
            action: if busy { "Merging\u{2026}" } else { "Merge" }.into(),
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
                let _ = browser.update(cx, |this, cx| this.run_panorama(window, cx));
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
    use super::{packed, progress};

    #[test]
    fn progress_names_the_stage_and_its_whole_percent() {
        assert_eq!(progress(packed(0, 0.0), false), "Reading frames 0%");
        assert_eq!(progress(packed(2, 0.426), false), "Matching frames 42%");
        assert_eq!(progress(packed(5, 1.7), false), "Blending 100%");
        assert_eq!(progress(packed(9, 0.5), false), "Working 50%");
        assert_eq!(progress(packed(3, 0.5), true), "Stopping\u{2026}");
    }
}
