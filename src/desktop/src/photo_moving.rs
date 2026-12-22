//! Moving or copying the chosen photos into a sidebar folder, as the Mac app does
//! (`AppShell+AssetDrop`): each photo goes on its own, a taken name asks Replace, Keep
//! Both or Skip, and whatever was skipped or failed is listed at the end. Photos get
//! there from the folder's menu or by a drag from the grid onto a folder.
use std::{
    collections::{HashSet, VecDeque},
    path::{Path, PathBuf},
};

use gpui::{
    accesskit::Role, div, prelude::*, px, AnyElement, Context, Hsla, SharedString, Task, Window,
};

use crate::{
    app::{Browser, Mode},
    diag,
    folder_menu::name_of,
    overlays,
    relocate::{relocate, Collision, Refused, Transfer},
    theme,
};

pub(crate) const MOVE_LABEL: &str = "Move Selected Here";
pub(crate) const COPY_LABEL: &str = "Copy Selected Here";
const RESULTS_HEIGHT: f32 = 240.0;

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Done,
    Skipped,
    Failed(String),
}

struct Batch {
    transfer: Transfer,
    into: PathBuf,
    waiting: VecDeque<PathBuf>,
    /// The photo whose name is taken, until Replace, Keep Both or Skip answers.
    taken: Option<PathBuf>,
    lines: Vec<(PathBuf, Outcome)>,
    /// Every photo has had its turn and the results are up.
    finished: bool,
}

impl Batch {
    fn succeeded(&self) -> usize {
        self.lines
            .iter()
            .filter(|(_, outcome)| *outcome == Outcome::Done)
            .count()
    }

    fn summary(&self) -> String {
        format!("{} of {} succeeded.", self.succeeded(), self.lines.len())
    }

    fn status(&self, outcome: &Outcome) -> String {
        match (outcome, self.transfer) {
            (Outcome::Done, Transfer::Move) => "Moved".to_owned(),
            (Outcome::Done, Transfer::Copy) => "Copied".to_owned(),
            (Outcome::Skipped, _) => "Skipped \u{2014} collision".to_owned(),
            (Outcome::Failed(reason), _) => reason.clone(),
        }
    }
}

/// The photos on their way to another folder, and the question or results on screen.
#[derive(Default)]
pub(crate) struct PhotoMoving {
    batch: Option<Batch>,
    running: Option<Task<()>>,
}

impl PhotoMoving {
    pub(crate) fn asking(&self) -> bool {
        self.batch
            .as_ref()
            .is_some_and(|batch| batch.taken.is_some() || batch.finished)
    }

    /// One batch at a time, and nothing else may write beside it.
    pub(crate) fn busy(&self) -> bool {
        self.batch.is_some()
    }
}

/// A photo picked up from the grid, drawn under the pointer as a count. The drop takes
/// the whole selection when the photo is part of one.
#[derive(Clone)]
pub(crate) struct DraggedPhoto {
    photo: PathBuf,
    count: usize,
    /// Where in the tile it was picked up: GPUI draws the drag from the tile's corner.
    grabbed: gpui::Point<gpui::Pixels>,
    fill: Hsla,
    edge: Hsla,
    ink: Hsla,
}

impl Render for DraggedPhoto {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let label = match self.count {
            1 => name_of(&self.photo),
            count => format!("{count} photos"),
        };
        div().pl(self.grabbed.x).pt(self.grabbed.y).child(
            div()
                .px(px(theme::space(2)))
                .py(px(theme::space(1)))
                .rounded(px(theme::radius("control")))
                .bg(self.fill)
                .border_1()
                .border_color(self.edge)
                .text_color(self.ink)
                .text_size(px(13.0))
                .child(label),
        )
    }
}

impl DraggedPhoto {
    pub(crate) fn photo(&self) -> &Path {
        &self.photo
    }

    pub(crate) fn picked_up_at(&self, grabbed: gpui::Point<gpui::Pixels>) -> Self {
        Self {
            grabbed,
            ..self.clone()
        }
    }
}

/// The Mac copies on Option; Windows and Linux file managers copy on Control.
fn transfer_for(modifiers: gpui::Modifiers) -> Transfer {
    let copies = if cfg!(target_os = "macos") {
        modifiers.alt
    } else {
        modifiers.control
    };
    if copies {
        Transfer::Copy
    } else {
        Transfer::Move
    }
}

#[derive(Clone, Copy)]
enum Answer {
    Replace,
    KeepBoth,
    Skip,
}

impl Browser {
    pub(crate) fn dragged(&self, index: usize) -> DraggedPhoto {
        let chosen = self.selection.contains(index);
        DraggedPhoto {
            photo: self.photos[index].path.clone(),
            count: if chosen { self.selection.len() } else { 1 },
            grabbed: gpui::Point::default(),
            fill: self.theme.raised,
            edge: self.theme.line,
            ink: self.theme.ink,
        }
    }

    pub(crate) fn drop_photos(
        &mut self,
        dragged: &DraggedPhoto,
        into: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let photos = self
            .context_targets(&dragged.photo)
            .into_iter()
            .map(|(photo, _)| photo)
            .collect();
        self.relocate_photos(transfer_for(window.modifiers()), photos, into, window, cx);
    }

    /// The chosen photos, in grid order, go into `into`.
    pub(crate) fn relocate_chosen(
        &mut self,
        transfer: Transfer,
        into: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let chosen = self
            .shown
            .iter()
            .copied()
            .filter(|&index| self.selection.contains(index))
            .filter_map(|index| self.photos.get(index))
            .map(|photo| photo.path.clone())
            .collect();
        self.relocate_photos(transfer, chosen, into, window, cx);
    }

    fn relocate_photos(
        &mut self,
        transfer: Transfer,
        photos: Vec<PathBuf>,
        into: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let menu = &self.grid_menu;
        let busy = menu.changing_files() || menu.folders.asking() || menu.naming.asking();
        let stays = photos.iter().all(|photo| photo.parent() == Some(into));
        if busy || stays || photos.is_empty() || self.mode == Mode::Edit {
            return;
        }
        let saving = self
            .photos
            .iter()
            .filter(|listed| photos.contains(&listed.path))
            .filter_map(|photo| photo.sidecar_target())
            .any(|sidecar| self.pending_writes.contains_key(&sidecar));
        if saving {
            self.error = Some("These photos are still saving. Try again in a moment.".into());
            cx.notify();
            return;
        }
        self.grid_menu.moving.batch = Some(Batch {
            transfer,
            into: into.to_path_buf(),
            waiting: photos.into(),
            taken: None,
            lines: Vec::new(),
            finished: false,
        });
        self.relocate_next(Collision::Fail, window, cx);
    }

    /// The photo that was asked about goes first, under the answer; the rest refuse a
    /// taken name so each one gets asked.
    fn relocate_next(&mut self, collision: Collision, window: &mut Window, cx: &mut Context<Self>) {
        let Some(batch) = self.grid_menu.moving.batch.as_mut() else {
            return;
        };
        let Some(photo) = batch.taken.take().or_else(|| batch.waiting.pop_front()) else {
            self.relocated_all(window, cx);
            return;
        };
        let (transfer, into) = (batch.transfer, batch.into.clone());
        self.grid_menu.moving.running = Some(cx.spawn_in(window, async move |this, cx| {
            let done = cx
                .background_executor()
                .spawn({
                    let photo = photo.clone();
                    async move { relocate(&photo, &into, None, transfer, collision) }
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(batch) = this.grid_menu.moving.batch.as_mut() else {
                    return;
                };
                let outcome = match done {
                    Err(Refused::Taken(_)) if collision == Collision::Fail => {
                        batch.taken = Some(photo);
                        cx.notify();
                        return;
                    }
                    Ok(landed) => {
                        for left in &landed.left_behind {
                            diag::log(format!("move: still there: {left}"));
                        }
                        match landed.left_behind.first() {
                            Some(left) => Outcome::Failed(format!("The old file stayed: {left}")),
                            None => Outcome::Done,
                        }
                    }
                    Err(refused) => {
                        diag::log(format!("move {}: {refused}", photo.display()));
                        Outcome::Failed(refused.to_string())
                    }
                };
                batch.lines.push((photo, outcome));
                this.relocate_next(Collision::Fail, window, cx);
            });
        }));
    }

    fn answer(&mut self, answer: Answer, window: &mut Window, cx: &mut Context<Self>) {
        let Some(batch) = self.grid_menu.moving.batch.as_mut() else {
            return;
        };
        match answer {
            Answer::Replace => self.relocate_next(Collision::Replace, window, cx),
            Answer::KeepBoth => self.relocate_next(Collision::AutoSuffix, window, cx),
            Answer::Skip => {
                if let Some(photo) = batch.taken.take() {
                    batch.lines.push((photo, Outcome::Skipped));
                }
                self.relocate_next(Collision::Fail, window, cx);
            }
        }
        cx.notify();
    }

    /// Moved photos leave the grid; the results stay up only when some did not make it.
    fn relocated_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.grid_menu.moving.running = None;
        let Some(batch) = self.grid_menu.moving.batch.as_mut() else {
            return;
        };
        let gone: Vec<PathBuf> = batch
            .lines
            .iter()
            .filter(|(_, outcome)| batch.transfer == Transfer::Move && *outcome == Outcome::Done)
            .map(|(photo, _)| photo.clone())
            .collect();
        let said = crate::announce::finished(
            match batch.transfer {
                Transfer::Move => "Moved",
                Transfer::Copy => "Copied",
            },
            batch.succeeded(),
            batch
                .lines
                .iter()
                .filter(|(_, outcome)| matches!(outcome, Outcome::Failed(_)))
                .count(),
        );
        if batch.succeeded() == batch.lines.len() {
            self.grid_menu.moving.batch = None;
        } else {
            batch.finished = true;
        }
        let from = gone.first().and_then(|photo| photo.parent());
        let wide = self.grid_menu.arranging.scope != crate::scope::Scope::Folder;
        let listed = |from: &&Path| wide || self.folder.as_deref() == Some(*from);
        if let Some(folder) = from.filter(listed).and(self.folder.as_deref()) {
            let folder = folder.to_path_buf();
            let leaving: HashSet<&Path> = gone.iter().map(PathBuf::as_path).collect();
            let next = self.neighbour_of(&leaving);
            let mode = self.mode;
            self.open(&folder, window, cx);
            let landed =
                next.and_then(|next| self.photos.iter().position(|photo| photo.path == next));
            if let Some(index) = landed {
                self.select(index, window, cx);
                self.show(mode, cx);
            }
        } else if let Some(open) = self.folder.clone() {
            self.refresh_subfolders(&open, cx);
        }
        self.announce(said);
        cx.notify();
    }

    /// Escape skips the photo being asked about, and closes the results. True when
    /// either was up.
    pub(crate) fn stop_photo_moving(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let moving = &mut self.grid_menu.moving;
        let Some(batch) = moving.batch.as_ref().filter(|_| moving.asking()) else {
            return false;
        };
        if batch.finished {
            moving.batch = None;
            cx.notify();
        } else {
            self.answer(Answer::Skip, window, cx);
        }
        true
    }

    pub(crate) fn photo_moving_sheet(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let batch = self.grid_menu.moving.batch.as_ref()?;
        let theme = &self.theme;
        if let Some(taken) = batch.taken.as_ref() {
            let answers = [
                ("Replace", Answer::Replace),
                ("Keep Both", Answer::KeepBoth),
                ("Skip", Answer::Skip),
            ]
            .map(|(label, answer)| {
                let chosen: overlays::Chosen = Box::new(
                    cx.listener(move |this, _, window, cx| this.answer(answer, window, cx)),
                );
                overlays::sheet_button(label, theme, chosen)
            });
            let title = format!("\u{201c}{}\u{201d} already exists here", name_of(taken));
            return Some(
                overlays::sheet(
                    title.into(),
                    "Choose what to do with this file.".into(),
                    answers.into(),
                    theme,
                    window,
                )
                .into_any_element(),
            );
        }
        if !batch.finished {
            return None;
        }
        let lines = batch.lines.iter().map(|(photo, outcome)| {
            let failed = matches!(outcome, Outcome::Failed(_));
            div()
                .flex()
                .justify_between()
                .gap(px(theme::space(2)))
                .text_size(px(13.0))
                .child(div().truncate().child(name_of(photo)))
                .child(
                    div()
                        .flex_none()
                        .max_w_1_2()
                        .text_color(if failed {
                            theme.error_text
                        } else {
                            theme.ink_muted
                        })
                        .child(SharedString::from(batch.status(outcome))),
                )
        });
        let list = div()
            .id("photo-moving-results")
            .role(Role::List)
            .aria_label("Results")
            .max_h(px(RESULTS_HEIGHT))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .py(px(theme::space(1)))
            .children(lines)
            .into_any_element();
        let done: overlays::Chosen = Box::new(cx.listener(|this, _, _, cx| {
            this.grid_menu.moving.batch = None;
            cx.notify();
        }));
        let title = match batch.transfer {
            Transfer::Move => "Move Results",
            Transfer::Copy => "Copy Results",
        };
        Some(
            overlays::sheet(
                title.into(),
                batch.summary().into(),
                vec![list, overlays::sheet_button("Done", theme, done)],
                theme,
                window,
            )
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn batch(transfer: Transfer, lines: Vec<Outcome>) -> Batch {
        Batch {
            transfer,
            into: PathBuf::from("/photos/keepers"),
            waiting: VecDeque::new(),
            taken: None,
            lines: lines
                .into_iter()
                .enumerate()
                .map(|(index, outcome)| (PathBuf::from(format!("/photos/{index}.dng")), outcome))
                .collect(),
            finished: true,
        }
    }

    #[test]
    fn the_summary_counts_only_the_photos_that_made_it() {
        let batch = batch(
            Transfer::Move,
            vec![
                Outcome::Done,
                Outcome::Skipped,
                Outcome::Failed("no room".into()),
            ],
        );
        assert_eq!(batch.summary(), "1 of 3 succeeded.");
    }

    #[test]
    fn each_line_says_what_happened_to_its_photo() {
        let moved = batch(Transfer::Move, Vec::new());
        let copied = batch(Transfer::Copy, Vec::new());
        assert_eq!(moved.status(&Outcome::Done), "Moved");
        assert_eq!(copied.status(&Outcome::Done), "Copied");
        assert_eq!(
            moved.status(&Outcome::Skipped),
            "Skipped \u{2014} collision"
        );
        assert_eq!(moved.status(&Outcome::Failed("no room".into())), "no room");
    }

    #[test]
    fn a_drop_copies_on_the_platforms_copy_key() {
        let copy_key = if cfg!(target_os = "macos") {
            gpui::Modifiers::alt()
        } else {
            gpui::Modifiers::control()
        };
        assert_eq!(transfer_for(copy_key), Transfer::Copy);
        assert_eq!(transfer_for(gpui::Modifiers::default()), Transfer::Move);
        assert_eq!(transfer_for(gpui::Modifiers::shift()), Transfer::Move);
    }

    #[test]
    fn a_question_or_the_results_hold_the_keys() {
        let mut moving = PhotoMoving::default();
        assert!(!moving.asking() && !moving.busy());
        moving.batch = Some(Batch {
            finished: false,
            ..batch(Transfer::Move, Vec::new())
        });
        assert!(moving.busy() && !moving.asking());
        if let Some(batch) = moving.batch.as_mut() {
            batch.taken = Some(PathBuf::from("/photos/a.dng"));
        }
        assert!(moving.asking());
    }
}
