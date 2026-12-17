//! Carrying edits to a photo that was renamed outside the app, as the Mac app's
//! `ExternalRenameReconciler` does on every scan of a folder (#2656). Each scan leaves a
//! fingerprint per photo (its size and EXIF capture time) in the app's cache; on the next
//! one, a photo that vanished and a photo that appeared are the same photo only when
//! exactly one on each side shares a fingerprint. Its sidecar, workflow variants and
//! conflict copies then move to the new name. Same folder only.
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use gpui::{Context, Window};
use serde::{Deserialize, Serialize};

use crate::{
    app::{Browser, Mode},
    diag,
    relocate::{identical, tail_of},
    trash::{edit_files, file_names, key, sidecar_stem},
};

#[cfg(test)]
mod tests;

/// The most capture times one scan reads for photos it has no fingerprint of yet, so the
/// first scan of a large folder warms up over several.
const WARM_UP: usize = 200;

/// The camera serial is part of the shared matcher's fingerprint; this shell's EXIF
/// reader has none, so a live fingerprint leaves it out on both sides.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Fingerprint {
    pub size: u64,
    pub captured_at: String,
    pub serial: Option<String>,
}

pub(crate) struct Candidate {
    pub name: String,
    pub fingerprint: Fingerprint,
}

/// The (old name, new name) pairs whose fingerprint exactly one photo on each side has.
pub(crate) fn matches(missing: &[Candidate], arrived: &[Candidate]) -> Vec<(String, String)> {
    let grouped = |side: &[Candidate]| {
        side.iter().fold(
            HashMap::<Fingerprint, Vec<String>>::new(),
            |mut groups, candidate| {
                groups
                    .entry(candidate.fingerprint.clone())
                    .or_default()
                    .push(candidate.name.clone());
                groups
            },
        )
    };
    let arrived = grouped(arrived);
    let mut pairs: Vec<(String, String)> = grouped(missing)
        .into_iter()
        .filter_map(
            |(fingerprint, old)| match (&old[..], &arrived.get(&fingerprint)?[..]) {
                ([old], [new]) => Some((old.clone(), new.clone())),
                _ => None,
            },
        )
        .collect();
    pairs.sort();
    pairs
}

/// What a scan remembers of one photo. No capture time means none could be read, which
/// keeps the photo out of matching and is not tried again until the file changes.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
struct Entry {
    size: u64,
    modified_ns: u64,
    captured_at: Option<String>,
}

#[derive(Serialize, Deserialize, Default, PartialEq, Eq)]
struct Index {
    entries: BTreeMap<String, Entry>,
}

pub(crate) struct Listed {
    pub name: String,
    pub size: u64,
    pub modified_ns: u64,
}

/// FNV-1a, so the index keeps its file name from one build of the app to the next.
fn folder_hash(folder: &Path) -> u64 {
    folder
        .to_string_lossy()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        })
}

pub(crate) fn index_path(cache: &Path, folder: &Path) -> PathBuf {
    cache
        .join("desktop-folders")
        .join(format!("{:016x}.json", folder_hash(folder)))
}

fn load(index: &Path) -> Index {
    fs::read_to_string(index)
        .ok()
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

fn save(index: &Path, contents: &Index) -> std::io::Result<()> {
    let folder = index.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(folder)?;
    let mut staged = tempfile::NamedTempFile::new_in(folder)?;
    staged.write_all(&serde_json::to_vec(contents)?)?;
    staged.persist(index)?;
    Ok(())
}

/// A copy that lands only where nothing is.
fn copy_new(from: &Path, to: &Path) -> std::io::Result<()> {
    let bytes = fs::read(from)?;
    fs::File::options()
        .write(true)
        .create_new(true)
        .open(to)?
        .write_all(&bytes)
}

/// Moves the edit files of `old`, which is gone, to `new`, which is there. Edits another
/// photo still reads are copied and stay, as all of them do while `owed`: another
/// renamed photo is still to receive them. Nothing moves when the new name already has
/// different edits, or when the two names pair with the same sidecar anyway. True when
/// an edit file was carried.
fn follow(folder: &Path, old: &str, new: &str, owed: bool) -> bool {
    let Ok(names) = file_names(folder) else {
        return false;
    };
    let (Some(old_stem), Some(new_stem)) = (sidecar_stem(old), sidecar_stem(new)) else {
        return false;
    };
    let stale = names.iter().any(|name| name == old) || !names.iter().any(|name| name == new);
    if stale || key(&old_stem) == key(&new_stem) {
        return false;
    }
    let edits = edit_files(&old_stem, &names);
    let carried: Vec<(PathBuf, PathBuf, bool)> = edits
        .taken
        .iter()
        .map(|name| (name, owed))
        .chain(edits.shared.iter().map(|name| (name, true)))
        .filter_map(|(name, stays)| {
            let landing = format!("{new_stem}{}", tail_of(name, &old_stem)?);
            let held = names.iter().find(|listed| key(listed) == key(&landing));
            Some((
                folder.join(name),
                folder.join(held.unwrap_or(&landing)),
                stays,
            ))
        })
        .collect();
    let blocked = carried
        .iter()
        .any(|(from, to, _)| to.symlink_metadata().is_ok() && !identical(from, to));
    if carried.is_empty() || blocked {
        return false;
    }
    // Every file is tried, whatever happened to the one before it.
    carried
        .iter()
        .map(|(from, to, stays)| {
            let landed = if to.symlink_metadata().is_ok() {
                Ok(())
            } else if *stays {
                copy_new(from, to)
            } else {
                fs::hard_link(from, to).or_else(|_| copy_new(from, to))
            };
            match landed {
                Ok(()) if !*stays => {
                    if let Err(error) = fs::remove_file(from) {
                        diag::log(format!(
                            "renamed outside: {} stayed: {error}",
                            from.display()
                        ));
                    }
                    true
                }
                Ok(()) => true,
                Err(error) => {
                    diag::log(format!("renamed outside: {}: {error}", to.display()));
                    false
                }
            }
        })
        .filter(|landed| *landed)
        .count()
        > 0
}

/// Follows the renames this scan of `folder` shows against the last one, then remembers
/// this scan. Returns the (old name, new name) pairs whose edits were carried.
pub(crate) fn reconcile(
    folder: &Path,
    listed: &[Listed],
    index: &Path,
    captured_at: impl Fn(&Path) -> Option<String>,
) -> Vec<(String, String)> {
    let previous = load(index);
    let present: HashSet<&str> = listed.iter().map(|photo| photo.name.as_str()).collect();
    let fingerprint = |size, captured_at| Fingerprint {
        size,
        captured_at,
        serial: None,
    };
    let missing: Vec<Candidate> = previous
        .entries
        .iter()
        .filter(|(name, _)| !present.contains(name.as_str()))
        .filter_map(|(name, entry)| {
            Some(Candidate {
                name: name.clone(),
                fingerprint: fingerprint(entry.size, entry.captured_at.clone()?),
            })
        })
        .collect();
    // A rename never changes the bytes, so only a new photo of a missing one's size is
    // worth an EXIF read.
    let sizes: HashSet<u64> = missing
        .iter()
        .map(|candidate| candidate.fingerprint.size)
        .collect();
    let just_read: HashMap<&str, Option<String>> = listed
        .iter()
        .filter(|photo| !previous.entries.contains_key(&photo.name) && sizes.contains(&photo.size))
        .map(|photo| (photo.name.as_str(), captured_at(&folder.join(&photo.name))))
        .collect();
    let arrived: Vec<Candidate> = listed
        .iter()
        .filter_map(|photo| {
            let captured_at = just_read.get(photo.name.as_str())?.clone()?;
            Some(Candidate {
                name: photo.name.clone(),
                fingerprint: fingerprint(photo.size, captured_at),
            })
        })
        .collect();
    let renames = matches(&missing, &arrived);
    let stem = |name: &str| sidecar_stem(name).map(|stem| key(&stem));
    let applied: Vec<(String, String)> = renames
        .iter()
        .enumerate()
        .filter(|(at, (old, new))| {
            let owed = renames[at + 1..]
                .iter()
                .any(|(later, _)| stem(later) == stem(old));
            follow(folder, old, new, owed)
        })
        .map(|(_, renamed)| renamed.clone())
        .collect();

    let mut warm_up = WARM_UP;
    let entries = listed
        .iter()
        .filter_map(|photo| {
            let unchanged = previous
                .entries
                .get(&photo.name)
                .filter(|entry| entry.size == photo.size && entry.modified_ns == photo.modified_ns);
            let captured_at = match (unchanged, just_read.get(photo.name.as_str())) {
                (Some(entry), _) => entry.captured_at.clone(),
                (None, Some(read)) => read.clone(),
                (None, None) if warm_up > 0 => {
                    warm_up -= 1;
                    captured_at(&folder.join(&photo.name))
                }
                (None, None) => return None,
            };
            let entry = Entry {
                size: photo.size,
                modified_ns: photo.modified_ns,
                captured_at,
            };
            Some((photo.name.clone(), entry))
        })
        .collect();
    let current = Index { entries };
    if current != previous {
        if let Err(error) = save(index, &current) {
            diag::log(format!("renamed outside: {}: {error}", index.display()));
        }
    }
    applied
}

impl Browser {
    /// Runs off the main thread after a folder opens; the folder is read again only when
    /// a rename brought edits along.
    pub(crate) fn follow_outside_renames(
        &self,
        folder: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = crate::app::cache_folder().map(|cache| index_path(&cache, folder)) else {
            return;
        };
        let folder = folder.to_path_buf();
        let followed = cx.background_executor().spawn({
            let folder = folder.clone();
            async move {
                // Every file, not the grid's tiles: a RAW's JPEG is renamed on its own.
                let listed: Vec<Listed> = crate::library::files(&folder)
                    .unwrap_or_default()
                    .iter()
                    .map(|photo| Listed {
                        name: photo.name.clone(),
                        size: photo.size,
                        modified_ns: u64::try_from(photo.modified_ns).unwrap_or(u64::MAX),
                    })
                    .collect();
                reconcile(&folder, &listed, &index, crate::info::captured_at)
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let applied = followed.await;
            if applied.is_empty() {
                return;
            }
            for (old, new) in &applied {
                diag::log(format!("renamed outside: {old} is now {new}"));
            }
            let _ = this.update_in(cx, |this, window, cx| {
                let still_open = this.folder.as_deref() == Some(folder.as_path());
                if !still_open || this.mode == Mode::Edit || this.grid_menu.changing_files() {
                    return;
                }
                let mode = this.mode;
                let shown = this
                    .selection
                    .cursor()
                    .and_then(|index| this.photos.get(index))
                    .map(|photo| photo.path.clone());
                this.open(&folder, window, cx);
                let kept = shown
                    .and_then(|path| this.photos.iter().position(|listed| listed.path == path));
                if let Some(index) = kept {
                    this.select(index, window, cx);
                    this.show(mode, cx);
                }
            });
        })
        .detach();
    }
}
