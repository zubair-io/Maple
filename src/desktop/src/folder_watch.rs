//! Watches the open folder, as the Mac's FolderChangeWatcher does: a photo or a folder
//! added, removed, renamed or rewritten outside Maple shows without reopening the folder.
//! A burst of changes is read once, after it rests; the grid is rebuilt only when the
//! listing really differs, so Maple's own sidecar saves cost one directory read.
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use futures::StreamExt;
use gpui::{Context, Task, Window};
use notify::{RecursiveMode, Watcher};

use crate::{
    app::{Browser, Mode},
    diag, folders,
    library::{self, Photo},
};

const REST: Duration = Duration::from_millis(300);
const BUSY_RETRY: Duration = Duration::from_millis(500);

pub(crate) struct Watch {
    folder: PathBuf,
    _watcher: notify::RecommendedWatcher,
    _task: Task<()>,
}

fn listed(photos: &[Photo]) -> impl Iterator<Item = (&Path, u64, u128)> {
    photos
        .iter()
        .map(|photo| (photo.path.as_path(), photo.size, photo.modified_ns))
}

/// Sidecars are left out: Maple writes them itself, and a tile reads its own.
pub(crate) fn changed(shown: &[Photo], found: &[Photo]) -> bool {
    !listed(shown).eq(listed(found))
}

impl Browser {
    pub(crate) fn watch_folder(
        &mut self,
        folder: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .watch
            .as_ref()
            .is_some_and(|watch| watch.folder == folder)
        {
            return;
        }
        self.watch = None;
        let (changes, mut changed) = futures::channel::mpsc::unbounded::<()>();
        let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            // Reading the folder raises access events of its own, which would loop.
            if event.is_ok_and(|event| !event.kind.is_access()) {
                let _ = changes.unbounded_send(());
            }
        })
        .and_then(|mut watcher| {
            watcher.watch(folder, RecursiveMode::NonRecursive)?;
            Ok(watcher)
        });
        let watcher = match watcher {
            Ok(watcher) => watcher,
            Err(error) => {
                diag::log(format!("watch {}: {error}", folder.display()));
                return;
            }
        };
        let watched = folder.to_path_buf();
        let task = cx.spawn_in(window, async move |this, cx| {
            while changed.next().await.is_some() {
                loop {
                    cx.background_executor().timer(REST).await;
                    if changed.try_recv().is_err() {
                        break;
                    }
                    while changed.try_recv().is_ok() {}
                }
                loop {
                    let Ok(pairs_as_one) = this.read_with(cx, |this, _| this.stack_pairs) else {
                        return;
                    };
                    let found = cx
                        .background_executor()
                        .spawn({
                            let folder = watched.clone();
                            async move {
                                (
                                    library::listing(&folder, pairs_as_one).ok(),
                                    folders::subfolders(&folder),
                                )
                            }
                        })
                        .await;
                    let settled = this.update_in(cx, |this, window, cx| {
                        this.adopt_listing(&watched, found.0.as_deref(), &found.1, window, cx)
                    });
                    match settled {
                        Ok(true) => break,
                        Ok(false) => cx.background_executor().timer(BUSY_RETRY).await,
                        Err(_) => return,
                    }
                }
            }
        });
        self.watch = Some(Watch {
            folder: folder.to_path_buf(),
            _watcher: watcher,
            _task: task,
        });
    }

    /// False while an edit or a file change is under way, so the caller reads again later.
    fn adopt_listing(
        &mut self,
        folder: &Path,
        found: Option<&[Photo]>,
        subfolders: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.folder.as_deref() != Some(folder) {
            return true;
        }
        let same = found.is_some_and(|found| !changed(&self.photos, found))
            && self.subfolders == subfolders;
        if same {
            return true;
        }
        if self.mode == Mode::Edit || self.grid_menu.changing_files() {
            return false;
        }
        self.reload(folder, window, cx);
        true
    }

    /// Reads the folder again and comes back to the same photo, checks, mode and scroll
    /// position.
    pub(crate) fn reload(&mut self, folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let mode = self.mode;
        let shown = self
            .selection
            .cursor()
            .and_then(|index| self.photos.get(index))
            .map(|photo| photo.path.clone());
        let checked: Vec<PathBuf> = self
            .selection
            .targets()
            .into_iter()
            .filter_map(|index| Some(self.photos.get(index)?.path.clone()))
            .collect();
        let offset = self.scroll.0.borrow().base_handle.offset();
        self.open(folder, window, cx);
        let kept = shown.and_then(|path| self.photos.iter().position(|listed| listed.path == path));
        if let Some(index) = kept {
            self.select(index, window, cx);
            self.show(mode, cx);
        }
        if !checked.is_empty() {
            let survivors: Vec<usize> = checked
                .iter()
                .filter_map(|path| self.photos.iter().position(|listed| &listed.path == path))
                .collect();
            self.selection.clear_chosen();
            self.selection.check(survivors);
            let shown = self.shown.clone();
            self.selection.keep_only(&shown);
        }
        self.scroll.0.borrow().base_handle.set_offset(offset);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::MediaKind;

    fn photo(name: &str, size: u64, modified_ns: u128) -> Photo {
        Photo {
            path: PathBuf::from(name),
            name: name.to_owned(),
            kind: MediaKind::Raw,
            modified_ns,
            size,
            sidecar: None,
        }
    }

    #[test]
    fn a_sidecar_alone_is_no_change() {
        let shown = [photo("a.dng", 10, 1)];
        let edited = [Photo {
            sidecar: Some(PathBuf::from("a.xmp")),
            ..photo("a.dng", 10, 1)
        }];
        assert!(!changed(&shown, &edited));
    }

    #[test]
    fn added_removed_renamed_and_rewritten_photos_are_changes() {
        let shown = [photo("a.dng", 10, 1), photo("b.dng", 20, 2)];
        assert!(changed(&shown, &shown[..1]));
        assert!(changed(&shown[..1], &shown));
        assert!(changed(
            &shown,
            &[photo("a.dng", 10, 1), photo("c.dng", 20, 2)]
        ));
        assert!(changed(
            &shown,
            &[photo("a.dng", 11, 1), photo("b.dng", 20, 2)]
        ));
        assert!(changed(
            &shown,
            &[photo("a.dng", 10, 3), photo("b.dng", 20, 2)]
        ));
        assert!(!changed(&shown, &shown.clone()));
    }
}
