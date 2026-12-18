//! Copy Settings, Paste Settings… and Sync Settings… from the selection bar, as the
//! Mac's `AdjustmentGroupPickerSheet`: choose the groups, see what the first photo would
//! change, then write the chosen groups to each selected photo's sidecar.
use std::path::PathBuf;

use gpui::{Context, Task, Window};
use raw_core::types::adjustment::{schema::AdjustmentGroup, AdjustmentModel};

use crate::{
    app::{Browser, Mode},
    library::Photo,
    transfer::{self, differences, every_group, Difference, Groups, Request},
};

mod queue;
mod view;

pub(crate) const COPY_LABEL: &str = "Copy Settings";
pub(crate) const PASTE_LABEL: &str = "Paste Settings\u{2026}";
pub(crate) const SYNC_LABEL: &str = "Sync Settings\u{2026}";
const HELD: &str = "Its rating is still being saved. Try again.";

/// The settings Copy Settings took, and the photo they came from.
#[derive(Clone)]
pub(crate) struct Copied {
    photo: Photo,
    model: AdjustmentModel,
}

enum Preview {
    Reading,
    Ready(Box<Request>, Vec<(AdjustmentGroup, Vec<Difference>)>),
    Failed(String),
}

pub(crate) struct Pasting {
    source: Copied,
    /// Sync Settings… took the source itself; Paste Settings… uses what was copied.
    sync: bool,
    targets: Vec<Photo>,
    groups: Groups,
    relative: bool,
    /// Which target the Before and After list reads.
    previewing: usize,
    preview: Preview,
    /// Counts the previews asked for, so a slow one cannot land over a newer choice.
    asked: u64,
    reading: Option<Task<()>>,
    applying: Option<Task<()>>,
    pasted: usize,
    failures: Option<Vec<(String, String)>>,
    /// Found at launch: the sheet asks whether to finish it.
    interrupted: bool,
}

#[derive(Default)]
pub(crate) struct Settings {
    pub(crate) copied: Option<Copied>,
    copying: Option<Task<()>>,
    pub(crate) pasting: Option<Pasting>,
}

impl Settings {
    pub(crate) fn busy(&self) -> bool {
        self.pasting
            .as_ref()
            .is_some_and(|pasting| pasting.applying.is_some())
    }
}

fn title(sync: bool, photos: usize) -> String {
    let verb = if sync { "Sync" } else { "Paste" };
    format!("{verb} Settings ({photos})")
}

fn previewed(source: &Copied, target: &Photo, groups: &Groups, relative: bool) -> Preview {
    let white_balance = groups.contains(AdjustmentGroup::WhiteBalance.id());
    let request = (|| {
        let relative = (relative && white_balance)
            .then(|| transfer::baseline(&source.photo, &source.model))
            .transpose()?;
        Ok::<_, String>(Request {
            source: source.model.clone(),
            groups: groups.clone(),
            relative,
        })
    })();
    let listed = request.and_then(|request| {
        let before = transfer::saved(target)?;
        let after = request.applied(target, &before)?;
        let listed = AdjustmentGroup::ALL
            .iter()
            .copied()
            .filter(|group| groups.contains(group.id()))
            .map(|group| (group, differences(group, &before, &after)))
            .collect();
        Ok((request, listed))
    });
    match listed {
        Ok((request, listed)) => Preview::Ready(Box::new(request), listed),
        Err(error) => Preview::Failed(error),
    }
}

impl Browser {
    /// The photo the keys act from, as the Mac's focused image; with none yet, the only
    /// checked photo.
    fn focused_photo(&self) -> Option<&Photo> {
        let checked = self.selection.targets();
        self.selection
            .cursor()
            .or_else(|| checked.first().copied().filter(|_| checked.len() == 1))
            .and_then(|index| self.photos.get(index))
    }

    fn selected_photos(&self) -> Vec<Photo> {
        self.shown
            .iter()
            .copied()
            .filter(|&index| self.selection.contains(index))
            .filter_map(|index| self.photos.get(index))
            .cloned()
            .collect()
    }

    pub(crate) fn can_copy_settings(&self) -> bool {
        self.focused_photo().is_some()
    }

    pub(crate) fn can_paste_settings(&self) -> bool {
        self.grid_menu.settings.copied.is_some() && !self.selection.is_empty()
    }

    /// Where Sync Settings… reads from: the focused photo when it is checked, as on the
    /// Mac, else the first checked photo. The sheet names it.
    fn sync_source(&self) -> Option<&Photo> {
        let checked = self.selection.targets();
        self.selection
            .cursor()
            .filter(|index| checked.contains(index))
            .or_else(|| checked.first().copied())
            .and_then(|index| self.photos.get(index))
    }

    pub(crate) fn can_sync_settings(&self) -> bool {
        self.selection.len() > 1
    }

    pub(crate) fn copy_settings(&mut self, cx: &mut Context<Self>) {
        let Some(photo) = self.focused_photo().cloned() else {
            return;
        };
        self.grid_menu.settings.copying = Some(cx.spawn(async move |this, cx| {
            let read = {
                let photo = photo.clone();
                cx.background_executor()
                    .spawn(async move { transfer::saved(&photo) })
                    .await
            };
            let _ = this.update(cx, |this, cx| {
                this.grid_menu.settings.copying = None;
                match read {
                    Ok(model) => this.grid_menu.settings.copied = Some(Copied { photo, model }),
                    Err(error) => this.error = Some(error.into()),
                }
                cx.notify();
            });
        }));
    }

    pub(crate) fn paste_settings(&mut self, cx: &mut Context<Self>) {
        let Some(source) = self.grid_menu.settings.copied.clone() else {
            return;
        };
        let targets = self.selected_photos();
        self.begin_pasting(source, false, targets, cx);
    }

    /// One checked photo's settings, as its sidecar holds them, onto the rest of the selection.
    pub(crate) fn sync_settings(&mut self, cx: &mut Context<Self>) {
        if !self.can_sync_settings() || self.grid_menu.settings.copying.is_some() {
            return;
        }
        let Some(photo) = self.sync_source().cloned() else {
            return;
        };
        let targets: Vec<Photo> = self
            .selected_photos()
            .into_iter()
            .filter(|target| target.path != photo.path)
            .collect();
        self.grid_menu.settings.copying = Some(cx.spawn(async move |this, cx| {
            let read = {
                let photo = photo.clone();
                cx.background_executor()
                    .spawn(async move { transfer::saved(&photo) })
                    .await
            };
            let _ = this.update(cx, |this, cx| {
                this.grid_menu.settings.copying = None;
                match read {
                    Ok(model) => this.begin_pasting(Copied { photo, model }, true, targets, cx),
                    Err(error) => this.error = Some(error.into()),
                }
                cx.notify();
            });
        }));
    }

    fn begin_pasting(
        &mut self,
        source: Copied,
        sync: bool,
        targets: Vec<Photo>,
        cx: &mut Context<Self>,
    ) {
        let menu = &self.grid_menu;
        if targets.is_empty() || menu.changing_files() || menu.asking() || self.mode != Mode::Browse
        {
            return;
        }
        self.grid_menu.settings.pasting = Some(Pasting {
            source,
            sync,
            targets,
            groups: every_group(),
            relative: false,
            previewing: 0,
            preview: Preview::Reading,
            asked: 0,
            reading: None,
            applying: None,
            pasted: 0,
            failures: None,
            interrupted: false,
        });
        self.preview_pasting(cx);
    }

    fn preview_pasting(&mut self, cx: &mut Context<Self>) {
        let Some(pasting) = self.grid_menu.settings.pasting.as_mut() else {
            return;
        };
        let Some(target) = pasting.targets.get(pasting.previewing).cloned() else {
            return;
        };
        pasting.asked += 1;
        pasting.preview = Preview::Reading;
        let (asked, source) = (pasting.asked, pasting.source.clone());
        let (groups, relative) = (pasting.groups.clone(), pasting.relative);
        pasting.reading = Some(cx.spawn(async move |this, cx| {
            let preview = cx
                .background_executor()
                .spawn(async move { previewed(&source, &target, &groups, relative) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(pasting) = this
                    .grid_menu
                    .settings
                    .pasting
                    .as_mut()
                    .filter(|pasting| pasting.asked == asked)
                {
                    pasting.preview = preview;
                    pasting.reading = None;
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// The Before and After list moves to the next or the previous target.
    fn preview_another(&mut self, forward: bool, cx: &mut Context<Self>) {
        let free = self
            .grid_menu
            .settings
            .pasting
            .as_mut()
            .filter(|pasting| pasting.applying.is_none());
        let Some(pasting) = free else {
            return;
        };
        let photos = pasting.targets.len().max(1);
        let step = if forward { 1 } else { photos - 1 };
        pasting.previewing = (pasting.previewing + step) % photos;
        self.preview_pasting(cx);
    }

    /// Escape closes the sheet, except while the sidecars are being written. True when it was up.
    pub(crate) fn stop_pasting(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.grid_menu.settings.pasting.is_none() {
            return false;
        }
        if !self.grid_menu.settings.busy() {
            let dropped = self.grid_menu.settings.pasting.take();
            if dropped.is_some_and(|pasting| pasting.interrupted) {
                queue::discard();
            }
            window.focus(&self.focus, cx);
            cx.notify();
        }
        true
    }

    fn apply_pasting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pasting) = self.grid_menu.settings.pasting.as_ref() else {
            return;
        };
        let Preview::Ready(request, _) = &pasting.preview else {
            return;
        };
        if pasting.applying.is_some() || pasting.failures.is_some() || pasting.groups.is_empty() {
            return;
        }
        let request = request.clone();
        let mut running = queue::Running::begin(
            &pasting.source.photo,
            &request,
            pasting.sync,
            &pasting.targets,
        );
        let targets: Vec<(Photo, bool)> = pasting
            .targets
            .iter()
            .map(|photo| {
                let held = photo
                    .sidecar_target()
                    .is_some_and(|sidecar| self.pending_writes.contains_key(&sidecar));
                (photo.clone(), held)
            })
            .collect();
        let folder: Option<PathBuf> = self.folder.clone();
        let applying = cx.spawn_in(window, async move |this, cx| {
            let mut failures = Vec::new();
            let asked = targets.len();
            for (done, (photo, held)) in targets.into_iter().enumerate() {
                let name = photo.name.clone();
                let request = request.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        if held {
                            return Err(HELD.to_owned());
                        }
                        transfer::paste(&photo, &request)
                    })
                    .await;
                failures.extend(result.err().map(|error| (name, error)));
                if let Some(running) = running.as_mut() {
                    running.advance();
                }
                let _ = this.update(cx, |this, cx| {
                    if let Some(pasting) = this.grid_menu.settings.pasting.as_mut() {
                        pasting.pasted = done + 1;
                    }
                    cx.notify();
                });
            }
            if let Some(running) = running {
                running.end();
            }
            let _ = this.update_in(cx, |this, window, cx| {
                this.announce(crate::announce::finished(
                    "Pasted settings to",
                    asked - failures.len(),
                    failures.len(),
                ));
                if failures.is_empty() {
                    this.grid_menu.settings.pasting = None;
                    window.focus(&this.focus, cx);
                } else if let Some(pasting) = this.grid_menu.settings.pasting.as_mut() {
                    pasting.applying = None;
                    pasting.failures = Some(failures);
                }
                if let Some(folder) = folder.filter(|folder| this.folder.as_ref() == Some(folder)) {
                    this.open(&folder, window, cx);
                }
                cx.notify();
            });
        });
        if let Some(pasting) = self.grid_menu.settings.pasting.as_mut() {
            pasting.applying = Some(applying);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::title;

    #[test]
    fn the_title_says_what_and_how_many() {
        assert_eq!(title(false, 3), "Paste Settings (3)");
        assert_eq!(title(true, 1), "Sync Settings (1)");
    }
}
