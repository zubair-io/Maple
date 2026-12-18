//! The running export's ledger, as the Mac's `NativeExportQueue` keeps one: what is
//! still to be written, where, and how. It is rewritten after every photo and removed
//! when the run ends, so one found at launch is an export that Maple was closed on,
//! and it is offered again.
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
};

use gpui::{AnyElement, Context, IntoElement, Window};
use serde::{Deserialize, Serialize};

use crate::{
    app::Browser,
    export::{Job, Plan},
    export_recipes, library,
    overlays::{self, Dialog},
};

const LEDGER: &str = "queue.json";
const LOCK: &str = "queue.lock";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Ledger {
    pub folder: PathBuf,
    pub plan: Plan,
    /// How many photos of the run were finished before the ones left.
    pub done: u64,
    pub left: Vec<PathBuf>,
}

/// An export in progress. The lock tells a second Maple that the ledger is not an
/// interrupted run.
pub(crate) struct Running {
    folder: PathBuf,
    ledger: Ledger,
    _lock: File,
}

fn locked(folder: &Path) -> Option<File> {
    fs::create_dir_all(folder).ok()?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(folder.join(LOCK))
        .ok()?;
    lock.try_lock().ok()?;
    Some(lock)
}

fn written(folder: &Path, ledger: &Ledger) -> Option<()> {
    let json = serde_json::to_vec_pretty(ledger).ok()?;
    let staged = maple_sidecar::shared_temp_file(folder).ok()?;
    fs::write(staged.path(), json).ok()?;
    staged.persist(folder.join(LEDGER)).ok().map(drop)
}

impl Running {
    /// None when the ledger cannot be kept; the export then runs without one.
    pub(crate) fn begin(folder: &Path, ledger: Ledger) -> Option<Self> {
        let lock = locked(folder)?;
        written(folder, &ledger)?;
        Some(Self {
            folder: folder.to_owned(),
            ledger,
            _lock: lock,
        })
    }

    /// The first photo left was exported, or failed for a reason the results give.
    pub(crate) fn advance(&mut self) {
        if !self.ledger.left.is_empty() {
            self.ledger.left.remove(0);
            self.ledger.done += 1;
        }
        let _ = written(&self.folder, &self.ledger);
    }

    pub(crate) fn end(self) {
        let _ = fs::remove_file(self.folder.join(LEDGER));
    }
}

/// The export Maple was closed on, unless another Maple is running it now.
pub(crate) fn interrupted(folder: &Path) -> Option<Ledger> {
    let json = fs::read(folder.join(LEDGER)).ok()?;
    let _lock = locked(folder)?;
    let ledger: Ledger = serde_json::from_slice(&json).ok()?;
    if ledger.left.is_empty() {
        let _ = fs::remove_file(folder.join(LEDGER));
        return None;
    }
    Some(ledger)
}

fn discard(folder: &Path) {
    if locked(folder).is_some() {
        let _ = fs::remove_file(folder.join(LEDGER));
    }
}

/// The photos left, as they are on disk now; one that is gone fails when its turn comes.
fn jobs(ledger: &Ledger) -> Vec<Job> {
    ledger
        .left
        .iter()
        .map(|path| {
            let listed = path
                .parent()
                .and_then(|folder| library::files(folder).ok())
                .and_then(|photos| photos.into_iter().find(|photo| &photo.path == path));
            Job {
                photo: listed.unwrap_or_else(|| library::Photo {
                    name: path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    kind: library::media_kind(path).unwrap_or(library::MediaKind::Raster),
                    path: path.clone(),
                    modified_ns: 0,
                    size: 0,
                    sidecar: None,
                }),
                model: None,
            }
        })
        .collect()
}

fn question(ledger: &Ledger) -> String {
    let photos = match ledger.left.len() {
        1 => "1 photo was".to_owned(),
        many => format!("{many} photos were"),
    };
    format!(
        "{photos} still waiting to be exported to {} when Maple closed. Cancel leaves the rest unexported.",
        ledger.folder.display()
    )
}

impl Browser {
    /// At launch: brings back the export Maple was closed on, to resume or drop.
    pub fn offer_interrupted_export(&mut self, cx: &mut Context<Self>) {
        let ledger = export_recipes::folder().and_then(|folder| interrupted(&folder));
        if let Some(ledger) = ledger {
            self.begin_interrupted_export(jobs(&ledger), ledger, cx);
        }
    }

    pub(crate) fn drop_interrupted_export(&mut self) {
        if let Some(folder) = export_recipes::folder() {
            discard(&folder);
        }
    }

    pub(crate) fn interrupted_export_sheet(
        &self,
        ledger: &Ledger,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let asked = Dialog {
            title: "Finish the Interrupted Export?".into(),
            message: question(ledger).into(),
            field: None,
            action: "Resume".into(),
            destructive: false,
            enabled: true,
        };
        let browser = cx.entity().downgrade();
        let dropping = browser.clone();
        let cancel = move |window: &mut Window, cx: &mut gpui::App| {
            let _ = dropping.update(cx, |this, cx| {
                this.stop_export(window, cx);
            });
        };
        overlays::dialog(asked, &self.theme, window, cancel, move |window, cx| {
            let _ = browser.update(cx, |this, cx| this.resume_export(window, cx));
        })
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::{Choices, Format, Size};

    fn ledger(left: &[&str]) -> Ledger {
        Ledger {
            folder: "/out".into(),
            plan: Plan::Sheet(Choices {
                format: Format::Tiff16,
                size: Size::Full,
                quality: 92,
            }),
            done: 0,
            left: left.iter().map(PathBuf::from).collect(),
        }
    }

    #[test]
    fn a_run_that_never_ended_is_found_with_what_was_left() {
        let folder = tempfile::tempdir().unwrap();
        let mut running = Running::begin(folder.path(), ledger(&["/a.dng", "/b.dng"])).unwrap();
        assert_eq!(interrupted(folder.path()), None);
        running.advance();
        drop(running);
        let found = interrupted(folder.path()).unwrap();
        assert_eq!(found.left, [PathBuf::from("/b.dng")]);
        assert_eq!(found.done, 1);
        assert_eq!(found.plan, ledger(&[]).plan);
    }

    #[test]
    fn a_run_that_ended_or_was_dropped_leaves_nothing_to_offer() {
        let folder = tempfile::tempdir().unwrap();
        let running = Running::begin(folder.path(), ledger(&["/a.dng"])).unwrap();
        running.end();
        assert_eq!(interrupted(folder.path()), None);
        drop(Running::begin(folder.path(), ledger(&["/a.dng"])).unwrap());
        discard(folder.path());
        assert_eq!(interrupted(folder.path()), None);
        let mut emptied = Running::begin(folder.path(), ledger(&["/a.dng"])).unwrap();
        emptied.advance();
        drop(emptied);
        assert_eq!(interrupted(folder.path()), None);
    }

    #[test]
    fn the_question_counts_the_photos_left() {
        assert!(question(&ledger(&["/a.dng"])).starts_with("1 photo was still waiting"));
        assert!(question(&ledger(&["/a.dng", "/b.dng"])).starts_with("2 photos were"));
    }
}
