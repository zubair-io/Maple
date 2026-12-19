//! What the culling and movement commands do: rate, flag and label the selection, and
//! move or extend the selection with the arrow keys.
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use gpui::{Context, Div, InteractiveElement, Window};
use maple_sidecar::{ColorLabel, Flag};

use crate::{
    app::{Browser, Mode},
    commands::*,
    culling::{self, Change, Written},
    diag,
    selection::Extend,
};

impl Browser {
    pub(crate) fn step(
        &mut self,
        delta: isize,
        extend: Extend,
        wrap: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(next) = next_position(&self.shown, self.selection.cursor(), delta, wrap) else {
            return;
        };
        self.choose(self.shown[next], extend, window, cx);
    }

    /// Up and Down move a row in the grid and one photo in Preview, where there are no rows.
    fn row_step(&self) -> isize {
        match self.mode {
            Mode::Browse => self.columns as isize,
            Mode::Preview | Mode::Edit => 1,
        }
    }

    fn move_by(
        &mut self,
        rows: bool,
        forward: bool,
        extend: Extend,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let across_groups = (rows && self.mode == Mode::Browse)
            .then(|| self.selection.cursor())
            .flatten()
            .and_then(|cursor| self.position_of(cursor))
            .map(|position| {
                let next = crate::grid_groups::row_neighbour(
                    &self.grid_menu.arranging.sections,
                    self.shown.len(),
                    if self.grid_menu.list { 1 } else { self.columns },
                    position,
                    forward,
                );
                next.map_or(0, |next| next as isize - position as isize)
            });
        let size = if rows { self.row_step() } else { 1 };
        let delta = across_groups.unwrap_or(if forward { size } else { -size });
        // Left and Right wrap round the ends, as on the Mac; rows and Shift ranges stop.
        let wrap = !rows && extend == Extend::Replace;
        self.step(delta, extend, wrap, window, cx);
    }

    pub(crate) fn movement_actions(&self, root: Div, cx: &mut Context<Self>) -> Div {
        root.on_action(cx.listener(|this, _: &NextPhoto, window, cx| {
            this.move_by(false, true, Extend::Replace, window, cx)
        }))
        .on_action(cx.listener(|this, _: &PreviousPhoto, window, cx| {
            this.move_by(false, false, Extend::Replace, window, cx)
        }))
        .on_action(cx.listener(|this, _: &RowDown, window, cx| {
            this.move_by(true, true, Extend::Replace, window, cx)
        }))
        .on_action(cx.listener(|this, _: &RowUp, window, cx| {
            this.move_by(true, false, Extend::Replace, window, cx)
        }))
        .on_action(cx.listener(|this, _: &ExtendNext, window, cx| {
            this.move_by(false, true, Extend::Range, window, cx)
        }))
        .on_action(cx.listener(|this, _: &ExtendPrevious, window, cx| {
            this.move_by(false, false, Extend::Range, window, cx)
        }))
        .on_action(cx.listener(|this, _: &ExtendRowDown, window, cx| {
            this.move_by(true, true, Extend::Range, window, cx)
        }))
        .on_action(cx.listener(|this, _: &ExtendRowUp, window, cx| {
            this.move_by(true, false, Extend::Range, window, cx)
        }))
        .on_action(cx.listener(|this, _: &SelectAll, window, cx| {
            let before = this.selection.cursor();
            let shown = this.shown.clone();
            this.selection.all(&shown);
            match this.selection.cursor() {
                Some(cursor) if before != Some(cursor) => this.load_preview(cursor, window, cx),
                _ => {}
            }
            cx.notify();
        }))
    }

    pub(crate) fn culling_actions(&self, root: Div, cx: &mut Context<Self>) -> Div {
        root.on_action(cx.listener(|this, _: &Rate0, _, cx| this.change(Change::Rating(0), cx)))
            .on_action(cx.listener(|this, _: &Rate1, _, cx| this.change(Change::Rating(1), cx)))
            .on_action(cx.listener(|this, _: &Rate2, _, cx| this.change(Change::Rating(2), cx)))
            .on_action(cx.listener(|this, _: &Rate3, _, cx| this.change(Change::Rating(3), cx)))
            .on_action(cx.listener(|this, _: &Rate4, _, cx| this.change(Change::Rating(4), cx)))
            .on_action(cx.listener(|this, _: &Rate5, _, cx| this.change(Change::Rating(5), cx)))
            .on_action(
                cx.listener(|this, _: &Pick, _, cx| this.change(Change::Flag(Flag::Pick), cx)),
            )
            .on_action(
                cx.listener(|this, _: &Reject, _, cx| this.change(Change::Flag(Flag::Reject), cx)),
            )
            .on_action(
                cx.listener(|this, _: &Unflag, _, cx| {
                    this.change(Change::Flag(Flag::Unflagged), cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &LabelRed, _, cx| this.toggle_label(ColorLabel::Red, cx)),
            )
            .on_action(
                cx.listener(|this, _: &LabelOrange, _, cx| {
                    this.toggle_label(ColorLabel::Orange, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &LabelYellow, _, cx| {
                    this.toggle_label(ColorLabel::Yellow, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &LabelGreen, _, cx| this.toggle_label(ColorLabel::Green, cx)),
            )
            .on_action(
                cx.listener(|this, _: &LabelBlue, _, cx| this.toggle_label(ColorLabel::Blue, cx)),
            )
            .on_action(
                cx.listener(|this, _: &LabelPurple, _, cx| {
                    this.toggle_label(ColorLabel::Purple, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &ClearLabel, _, cx| this.change(Change::Label(None), cx)),
            )
            .on_action(
                cx.listener(|this, _: &MoveToTrash, window, cx| this.trash_chosen(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &RenamePhoto, window, cx| this.rename_chosen(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &FilterFolder, window, cx| this.begin_search(window, cx)),
            )
    }

    /// A colour key on photos that all carry that colour takes it off, as in Lightroom.
    fn toggle_label(&mut self, label: ColorLabel, cx: &mut Context<Self>) {
        let targets = self.selection.targets();
        let all_have_it = !targets.is_empty()
            && targets.iter().all(|index| {
                self.culling.get(*index).and_then(|culling| culling.label) == Some(label)
            });
        let change = Change::Label((!all_have_it).then_some(label));
        self.change(change, cx);
    }

    /// Shown at once; the writer's result then replaces it with what the file says.
    /// Every photo backed by a changed sidecar shows the change, so a RAW and its JPEG
    /// twin stay in step; each sidecar is written once.
    pub(crate) fn change(&mut self, change: Change, cx: &mut Context<Self>) {
        self.change_photos(self.selection.targets(), change, cx);
    }

    /// Preview's Info panel changes the photo on screen, whatever else is chosen.
    pub(crate) fn change_photos(
        &mut self,
        photos: Vec<usize>,
        change: Change,
        cx: &mut Context<Self>,
    ) {
        // A folder or photo on its way to a new name or the trash takes its sidecars with it.
        if self.grid_menu.changing_files() {
            return;
        }
        let sidecars: BTreeSet<PathBuf> = photos
            .into_iter()
            .filter_map(|index| self.photos.get(index)?.sidecar_target())
            .collect();
        if !sidecars.is_empty() {
            self.announce(crate::announce::culled(change, sidecars.len()));
        }
        for sidecar in sidecars {
            let backing = self.backed_by(&sidecar).to_vec();
            culling::change_local(
                &mut self.culling,
                &mut self.changed_since_read,
                &backing,
                |culling| change.applied_to(culling),
            );
            if self.writer.queue(sidecar.clone(), change) {
                *self.pending_writes.entry(sidecar).or_default() += 1;
            } else {
                diag::log("sidecar writer stopped");
            }
        }
        self.refilter();
        cx.notify();
    }

    pub(crate) fn backed_by(&self, sidecar: &Path) -> &[usize] {
        self.by_sidecar.get(sidecar).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn adopt_written(&mut self, written: Written, cx: &mut Context<Self>) {
        let still_pending = match self.pending_writes.get_mut(&written.sidecar) {
            Some(count) if *count > 1 => {
                *count -= 1;
                true
            }
            _ => {
                self.pending_writes.remove(&written.sidecar);
                false
            }
        };
        let backed = self.backed_by(&written.sidecar).to_vec();
        let Some(&first) = backed.first() else {
            return;
        };
        match written.result {
            // A later change to this sidecar is still queued: what's shown already includes it.
            Ok(_) if still_pending => {}
            Ok(culling) => {
                for index in backed {
                    self.culling[index] = culling.clone();
                }
                self.written_sidecars.insert(written.sidecar.clone());
            }
            Err(error) => {
                diag::log(format!("{}: {error}", written.sidecar.display()));
                self.error =
                    Some(format!("Couldn't save {}: {error}", self.photos[first].name).into());
            }
        }
        self.refilter();
        cx.notify();
    }
}

/// Where a step of `delta` from the photo `cursor` lands in `shown`, the grid's order.
/// A cursor the filter now hides still has a place between its neighbours, so unflagging
/// under Picks moves on rather than back to the start. That place is exact while the
/// grid is in name order, and a nearby one under another order.
pub(crate) fn next_position(
    shown: &[usize],
    cursor: Option<usize>,
    delta: isize,
    wrap: bool,
) -> Option<usize> {
    let last = shown.len().checked_sub(1)?;
    let Some(cursor) = cursor else {
        return Some(0);
    };
    let place = shown
        .iter()
        .position(|photo| *photo == cursor)
        .ok_or_else(|| shown.partition_point(|photo| *photo < cursor));
    let target = match place {
        Ok(position) => position as isize + delta,
        Err(after) if delta > 0 => after as isize + delta - 1,
        Err(after) => after as isize + delta,
    };
    Some(match (wrap, target) {
        (true, target) if target < 0 => last,
        (true, target) if target > last as isize => 0,
        (_, target) => target.clamp(0, last as isize) as usize,
    })
}

#[cfg(test)]
mod tests {
    use super::next_position;

    #[test]
    fn steps_follow_the_grid_and_wrap_only_when_asked() {
        let shown = [1, 4, 6, 9];
        assert_eq!(next_position(&shown, None, 1, true), Some(0));
        assert_eq!(next_position(&shown, Some(4), 1, false), Some(2));
        assert_eq!(next_position(&shown, Some(9), 1, true), Some(0));
        assert_eq!(next_position(&shown, Some(1), -1, true), Some(3));
        assert_eq!(next_position(&shown, Some(9), 4, false), Some(3));
        assert_eq!(next_position(&shown, Some(5), 1, false), Some(2));
        assert_eq!(next_position(&shown, Some(5), -1, false), Some(1));
        assert_eq!(next_position(&[], Some(5), 1, true), None);
    }
}
