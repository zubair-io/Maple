//! The running paste's ledger, as the Mac's `BatchAdjustmentTransfer` keeps one: the
//! copied settings and the photos still waiting for them. One found at launch is a
//! paste Maple was closed on, and it is offered again.
use std::path::{Path, PathBuf};

use gpui::{AnyElement, Context, IntoElement, Window};
use maple_sidecar::SidecarDocument;
use raw_core::types::adjustment::{schema::AdjustmentGroup, AdjustmentModel};
use serde::{Deserialize, Serialize};

use super::{Copied, Pasting, Preview};
use crate::{
    app::Browser,
    export_queue::listed,
    ledger::{self, Kept},
    library::Photo,
    overlays::{self, Dialog},
    transfer::{Baseline, Request},
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Ledger {
    source: PathBuf,
    /// The copied settings, written as a sidecar.
    settings: String,
    groups: Vec<String>,
    relative: Option<Baseline>,
    sync: bool,
    left: Vec<PathBuf>,
}

fn written(model: &AdjustmentModel) -> Option<String> {
    let mut document = SidecarDocument::default();
    document.model = model.clone();
    document.serialize().ok()
}

impl Ledger {
    fn of(source: &Photo, request: &Request, sync: bool, targets: &[Photo]) -> Option<Self> {
        Some(Self {
            source: source.path.clone(),
            settings: written(&request.source)?,
            groups: request.groups.iter().map(|&id| id.to_owned()).collect(),
            relative: request.relative,
            sync,
            left: targets.iter().map(|photo| photo.path.clone()).collect(),
        })
    }

    fn request(&self) -> Option<Request> {
        Some(Request {
            source: SidecarDocument::parse(&self.settings).ok()?.model,
            groups: AdjustmentGroup::ALL
                .iter()
                .map(|group| group.id())
                .filter(|id| self.groups.iter().any(|kept| kept == id))
                .collect(),
            relative: self.relative,
        })
    }
}

fn file() -> Option<PathBuf> {
    crate::presets::folder().map(|presets| presets.with_file_name("transfers").join("paste.json"))
}

pub(super) struct Running {
    kept: Kept,
    ledger: Ledger,
}

impl Running {
    fn kept_in(file: PathBuf, ledger: Ledger) -> Option<Self> {
        let kept = Kept::begin(file, &ledger)?;
        Some(Self { kept, ledger })
    }

    /// None when the ledger cannot be kept; the paste then runs without one.
    pub(super) fn begin(
        source: &Photo,
        request: &Request,
        sync: bool,
        targets: &[Photo],
    ) -> Option<Self> {
        Self::kept_in(file()?, Ledger::of(source, request, sync, targets)?)
    }

    /// The first photo left took the settings, or failed for a reason the results give.
    pub(super) fn advance(&mut self) {
        if !self.ledger.left.is_empty() {
            self.ledger.left.remove(0);
        }
        self.kept.write(&self.ledger);
    }

    pub(super) fn end(self) {
        self.kept.end();
    }
}

fn interrupted(file: &Path) -> Option<Ledger> {
    let found: Ledger = ledger::interrupted(file)?;
    if found.left.is_empty() || found.request().is_none() {
        ledger::discard(file);
        return None;
    }
    Some(found)
}

pub(super) fn discard() {
    if let Some(file) = file() {
        ledger::discard(&file);
    }
}

fn question(photos: usize, source: &str) -> String {
    let waiting = match photos {
        1 => "1 photo was".to_owned(),
        many => format!("{many} photos were"),
    };
    format!(
        "{waiting} still waiting for the settings from {source} when Maple closed. Cancel leaves the rest unchanged."
    )
}

impl Browser {
    /// At launch: brings back the paste Maple was closed on, to resume or drop. It
    /// waits its turn behind an interrupted export.
    pub fn offer_interrupted_paste(&mut self, cx: &mut Context<Self>) {
        if self.grid_menu.export.is_some() || self.grid_menu.settings.pasting.is_some() {
            return;
        }
        let Some(found) = file().and_then(|file| interrupted(&file)) else {
            return;
        };
        let Some(request) = found.request() else {
            return;
        };
        self.grid_menu.settings.pasting = Some(Pasting {
            source: Copied {
                photo: listed(&found.source),
                model: request.source.clone(),
            },
            sync: found.sync,
            targets: found.left.iter().map(|path| listed(path)).collect(),
            groups: request.groups.clone(),
            relative: request.relative.is_some(),
            previewing: 0,
            preview: Preview::Ready(Box::new(request), Vec::new()),
            asked: 0,
            reading: None,
            applying: None,
            pasted: 0,
            failures: None,
            interrupted: true,
        });
        cx.notify();
    }

    fn resume_pasting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pasting) = self.grid_menu.settings.pasting.as_mut() {
            pasting.interrupted = false;
        }
        self.apply_pasting(window, cx);
    }

    pub(super) fn interrupted_paste_sheet(
        &self,
        pasting: &Pasting,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let asked = Dialog {
            title: "Finish the Interrupted Paste?".into(),
            message: question(pasting.targets.len(), &pasting.source.photo.name).into(),
            field: None,
            action: "Resume".into(),
            destructive: false,
            enabled: true,
        };
        let browser = cx.entity().downgrade();
        let dropping = browser.clone();
        let cancel = move |window: &mut Window, cx: &mut gpui::App| {
            let _ = dropping.update(cx, |this, cx| {
                this.stop_pasting(window, cx);
            });
        };
        overlays::dialog(asked, &self.theme, window, cancel, move |window, cx| {
            let _ = browser.update(cx, |this, cx| this.resume_pasting(window, cx));
        })
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transfer::every_group;

    fn photo(path: &str) -> Photo {
        listed(Path::new(path))
    }

    fn request() -> Request {
        let source = AdjustmentModel {
            exposure: 0.75,
            contrast: -12.0,
            ..AdjustmentModel::default()
        };
        Request {
            source,
            groups: every_group(),
            relative: Some(Baseline {
                as_shot: (5200.0, 4.0),
                edited: (6100.0, -3.0),
            }),
        }
    }

    #[test]
    fn a_paste_that_never_ended_is_found_with_its_settings_and_what_was_left() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("paste.json");
        let asked = request();
        let ledger = Ledger::of(
            &photo("/a.dng"),
            &asked,
            true,
            &[photo("/b.dng"), photo("/c.dng")],
        )
        .unwrap();
        let mut running = Running::kept_in(file.clone(), ledger).unwrap();
        assert_eq!(interrupted(&file), None);
        running.advance();
        drop(running);
        let found = interrupted(&file).unwrap();
        assert_eq!(found.left, [PathBuf::from("/c.dng")]);
        assert_eq!(found.source, PathBuf::from("/a.dng"));
        assert!(found.sync);
        let kept = found.request().unwrap();
        assert_eq!(kept.source.exposure, 0.75);
        assert_eq!(kept.source.contrast, -12.0);
        assert_eq!(kept.groups, asked.groups);
        assert_eq!(kept.relative, asked.relative);
    }

    #[test]
    fn a_paste_that_ended_or_has_nothing_left_is_not_offered() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("paste.json");
        let ledger =
            || Ledger::of(&photo("/a.dng"), &request(), false, &[photo("/b.dng")]).unwrap();
        Running::kept_in(file.clone(), ledger()).unwrap().end();
        assert_eq!(interrupted(&file), None);
        let mut emptied = Running::kept_in(file.clone(), ledger()).unwrap();
        emptied.advance();
        drop(emptied);
        assert_eq!(interrupted(&file), None);
        assert!(!file.exists());
    }

    #[test]
    fn the_question_counts_the_photos_left_and_names_the_source() {
        assert!(question(1, "a.dng")
            .starts_with("1 photo was still waiting for the settings from a.dng"));
        assert!(question(4, "a.dng").starts_with("4 photos were"));
    }
}
