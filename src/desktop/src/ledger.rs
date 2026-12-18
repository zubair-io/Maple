//! A file that says what a long run still has to do. It is rewritten as the run moves
//! and removed when the run ends, so one found at launch is a run Maple was closed on.
//! A lock beside it tells a second Maple that the run is alive.
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
};

use serde::{de::DeserializeOwned, Serialize};

pub(crate) struct Kept {
    file: PathBuf,
    _lock: File,
}

fn locked(file: &Path) -> Option<File> {
    fs::create_dir_all(file.parent()?).ok()?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(file.with_extension("lock"))
        .ok()?;
    lock.try_lock().ok()?;
    Some(lock)
}

fn written(file: &Path, ledger: &impl Serialize) -> Option<()> {
    let json = serde_json::to_vec_pretty(ledger).ok()?;
    let staged = maple_sidecar::shared_temp_file(file.parent()?).ok()?;
    fs::write(staged.path(), json).ok()?;
    staged.persist(file).ok().map(drop)
}

impl Kept {
    /// None when the ledger cannot be kept; the run then goes on without one.
    pub(crate) fn begin(file: PathBuf, ledger: &impl Serialize) -> Option<Self> {
        let lock = locked(&file)?;
        written(&file, ledger)?;
        Some(Self { file, _lock: lock })
    }

    pub(crate) fn write(&self, ledger: &impl Serialize) {
        let _ = written(&self.file, ledger);
    }

    pub(crate) fn end(self) {
        let _ = fs::remove_file(&self.file);
    }
}

/// The ledger of a run Maple was closed on, unless another Maple is running it now.
pub(crate) fn interrupted<T: DeserializeOwned>(file: &Path) -> Option<T> {
    let json = fs::read(file).ok()?;
    let _lock = locked(file)?;
    serde_json::from_slice(&json).ok()
}

pub(crate) fn discard(file: &Path) {
    if locked(file).is_some() {
        let _ = fs::remove_file(file);
    }
}
