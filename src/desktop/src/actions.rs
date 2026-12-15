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
    culling::{Change, Written},
    diag,
    selection::Extend,
};

impl Browser {
    /// Up and Down move a row in the grid and one photo in Preview, where there are no rows.
    fn row_step(&self) -> isize {
        match self.mode {
            Mode::Browse => self.columns as isize,
            Mode::Preview => 1,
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
        let size = if rows { self.row_step() } else { 1 };
        let delta = if forward { size } else { -size };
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

    /// The photo Preview shows, which may have left the filtered selection after a change.
    pub(crate) fn change_shown(&mut self, change: Change, cx: &mut Context<Self>) {
        if let Some(index) = self.selection.cursor() {
            self.change_photos(vec![index], change, cx);
        }
    }

    fn change_photos(&mut self, photos: Vec<usize>, change: Change, cx: &mut Context<Self>) {
        let sidecars: BTreeSet<PathBuf> = photos
            .into_iter()
            .filter_map(|index| self.photos.get(index)?.sidecar_target())
            .collect();
        for sidecar in sidecars {
            for index in self.backed_by(&sidecar).to_vec() {
                self.culling[index] = change.applied_to(&self.culling[index]);
                self.changed_since_read.insert(index);
            }
            if self.writer.queue(sidecar.clone(), change) {
                *self.pending_writes.entry(sidecar).or_default() += 1;
            } else {
                diag::log("sidecar writer stopped");
            }
        }
        self.refilter();
        cx.notify();
    }

    fn backed_by(&self, sidecar: &Path) -> &[usize] {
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
