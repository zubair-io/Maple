//! Maple's own trash, for a drive whose system trash refuses a file: the layout the Mac
//! app keeps on a share (`LocalFileOperations+Trash`, `TrashMarker`). A photo moves to
//! `.maple/trash/<its path under the saved folder>` with the edit files only it reads, and
//! an empty folder beside it, `<name>.trashed-YYYY-MM-DD`, records the day. Restore puts
//! it back, under `<stem>.restored[.N]` when its name was taken meanwhile. Only
//! [`delete`] and [`sweep`] remove anything for good, and only inside that folder.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use raw_core::filename::{TRASH_ORIGINAL_PATH_SUFFIX, TRASH_RESTORE_COLLISION_SUFFIX};

mod day;
mod origin;
#[cfg(test)]
mod tests;

pub(crate) use day::Day;

use crate::{
    diag,
    relocate::{relocate, Collision, Refused, Transfer},
    trash::{edit_files, file_names, is_staging, owns_edits, sidecar_stem},
};

pub(crate) const DAYS_KEPT: i64 = 30;
const TRASHED: &str = ".trashed-";
/// The Mac leaves this beside an item a copy-only restore already put back: hidden from
/// the list, and aged out like the rest.
const RESTORED: &str = ".restored-";
const FREE_NAME_ATTEMPTS: usize = 1000;

pub(crate) fn folder_of(root: &Path) -> PathBuf {
    root.join(".maple").join("trash")
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn is_hidden(name: &str) -> bool {
    name.starts_with('.')
}

fn is_sidecar(name: &str) -> bool {
    name.to_lowercase().ends_with(".xmp")
}

/// The trash folder that mirrors where `item` sits under `root`.
fn landing_folder(item: &Path, root: &Path) -> Result<PathBuf, String> {
    item.parent()
        .and_then(|parent| parent.strip_prefix(root).ok())
        .filter(|inside| !inside.starts_with(".maple"))
        .map(|inside| folder_of(root).join(inside))
        .ok_or_else(|| format!("{} is not in a saved folder", name_of(item)))
}

struct Marker<'a> {
    item: &'a str,
    day: Day,
    restored: bool,
}

fn marker(name: &str) -> Option<Marker<'_>> {
    [(TRASHED, false), (RESTORED, true)]
        .into_iter()
        .find_map(|(tag, restored)| {
            let at = name.rfind(tag)?;
            let item = &name[..at];
            let day = Day::parse(&name[at + tag.len()..])?;
            (!item.is_empty()).then_some(Marker {
                item,
                day,
                restored,
            })
        })
}

fn markers_of(item: &Path) -> Vec<PathBuf> {
    let name = name_of(item);
    let Some(Ok(listed)) = item.parent().map(fs::read_dir) else {
        return Vec::new();
    };
    listed
        .flatten()
        .filter(|entry| {
            marker(&entry.file_name().to_string_lossy()).is_some_and(|found| found.item == name)
        })
        .map(|entry| entry.path())
        .collect()
}

fn unmark(item: &Path) {
    for marker in markers_of(item) {
        let _ = fs::remove_dir(marker);
    }
}

fn mark(item: &Path, day: Day) {
    unmark(item);
    let marker = item.with_file_name(format!("{}{TRASHED}{day}", name_of(item)));
    if let Err(error) = fs::create_dir(&marker) {
        diag::log(format!("trash: no date for {}: {error}", item.display()));
    }
}

/// Moves `photo` and the edit files only it reads into the trash of `root`.
pub(crate) fn keep(photo: &Path, root: &Path) -> Result<PathBuf, String> {
    let folder = landing_folder(photo, root)?;
    let moved = relocate(photo, &folder, None, Transfer::Move, Collision::AutoSuffix)
        .map_err(|refused| refused.to_string())?;
    for line in &moved.left_behind {
        diag::log(format!("trash: {line}"));
    }
    mark(&moved.photo, Day::today());
    if let Ok(original) = photo.strip_prefix(root) {
        origin::record(&moved.photo, original);
    }
    Ok(moved.photo)
}

/// Moves `folder` whole into the trash of `root`, and dates every file in it, so each
/// one lists, restores and ages out as a photo trashed alone does.
pub(crate) fn keep_folder(folder: &Path, root: &Path) -> Result<PathBuf, String> {
    let parent = landing_folder(folder, root)?;
    fs::create_dir_all(&parent).map_err(|error| error.to_string())?;
    let name = name_of(folder);
    let target = std::iter::once(name.clone())
        .chain((1..=FREE_NAME_ATTEMPTS).map(|count| format!("{name}.{count}")))
        .map(|candidate| parent.join(candidate))
        .find(|candidate| candidate.symlink_metadata().is_err())
        .ok_or_else(|| Refused::Taken(name).to_string())?;
    fs::rename(folder, &target).map_err(|error| error.to_string())?;
    let today = Day::today();
    let came_from = folder.strip_prefix(root).ok();
    for listing in walk(&target) {
        let inner = listing.folder.strip_prefix(&target).ok();
        for file in listing.files.iter().filter(|file| !is_sidecar(file)) {
            let trashed = listing.folder.join(file);
            mark(&trashed, today);
            if let (Some(came_from), Some(inner)) = (came_from, inner) {
                origin::record(&trashed, &came_from.join(inner).join(file));
            }
        }
    }
    Ok(target)
}

struct Listing {
    folder: PathBuf,
    files: Vec<String>,
    markers: Vec<String>,
}

/// Every folder under `top` with what it holds, hidden names left out. A folder that
/// can't be read lists nothing: the trash shows what it can reach.
fn walk(top: &Path) -> Vec<Listing> {
    let mut waiting = vec![top.to_path_buf()];
    let mut listings = Vec::new();
    while let Some(folder) = waiting.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        let (folders, files): (Vec<_>, Vec<_>) = entries
            .flatten()
            .map(|entry| {
                let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
                (entry.file_name().to_string_lossy().into_owned(), is_folder)
            })
            .filter(|(name, _)| !is_hidden(name))
            .partition(|(_, is_folder)| *is_folder);
        let (markers, inner): (Vec<String>, Vec<String>) = folders
            .into_iter()
            .map(|(name, _)| name)
            .partition(|name| marker(name).is_some());
        waiting.extend(inner.iter().map(|name| folder.join(name)));
        listings.push(Listing {
            folder,
            files: files.into_iter().map(|(name, _)| name).collect(),
            markers,
        });
    }
    listings
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Trashed {
    pub path: PathBuf,
    /// Where it was, under the saved folder.
    pub original: PathBuf,
    /// None when no marker says: such an item never ages out.
    pub day: Option<Day>,
}

impl Trashed {
    pub(crate) fn name(&self) -> String {
        name_of(&self.original)
    }
}

struct Entry {
    item: Trashed,
    restored: Option<Day>,
}

fn entries(root: &Path) -> Vec<Entry> {
    let bin = folder_of(root);
    walk(&bin)
        .into_iter()
        .flat_map(|listing| {
            let dated = |name: &str, restored: bool| {
                listing
                    .markers
                    .iter()
                    .filter_map(|listed| marker(listed))
                    .find(|found| found.item == name && found.restored == restored)
                    .map(|found| found.day)
            };
            let inside = listing
                .folder
                .strip_prefix(&bin)
                .unwrap_or(Path::new(""))
                .to_path_buf();
            listing
                .files
                .iter()
                .filter(|name| {
                    !is_sidecar(name)
                        && !is_staging(name)
                        && marker(name).is_none()
                        && !origin::is_record(name)
                })
                .map(|name| Entry {
                    item: Trashed {
                        path: listing.folder.join(name),
                        original: origin::recorded(&listing.folder.join(name))
                            .unwrap_or_else(|| inside.join(name)),
                        day: dated(name, false),
                    },
                    restored: dated(name, true),
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// What can be restored, newest first.
pub(crate) fn list(root: &Path) -> Vec<Trashed> {
    let mut items: Vec<Trashed> = entries(root)
        .into_iter()
        .filter(|entry| entry.restored.is_none())
        .map(|entry| entry.item)
        .collect();
    items.sort_by(|a, b| b.day.cmp(&a.day).then_with(|| a.original.cmp(&b.original)));
    items
}

/// Where `item` sits under the trash of `root`, by the paths the volume resolves: a link
/// or a `..` never reaches outside it.
fn inside_trash(item: &Path, root: &Path) -> Result<PathBuf, String> {
    let outside = || format!("{} is not in this trash", name_of(item));
    let bin = fs::canonicalize(folder_of(root)).map_err(|_| outside())?;
    let real = fs::canonicalize(item).map_err(|_| outside())?;
    real.parent()
        .and_then(|parent| parent.strip_prefix(&bin).ok())
        .filter(|_| real.is_file())
        .map(Path::to_path_buf)
        .ok_or_else(outside)
}

/// `name`, then `stem.restored.ext`, `stem.restored.1.ext` and on (#4139).
fn restored_names(name: &str) -> impl Iterator<Item = String> + '_ {
    let extension = Path::new(name)
        .extension()
        .map(|found| found.to_string_lossy().into_owned());
    let stem = match &extension {
        Some(extension) => &name[..name.len() - extension.len() - 1],
        None => name,
    };
    let tail = extension.map_or_else(String::new, |extension| format!(".{extension}"));
    let numbered = (0..=FREE_NAME_ATTEMPTS).map(move |count| match count {
        0 => format!("{stem}{TRASH_RESTORE_COLLISION_SUFFIX}{tail}"),
        _ => format!("{stem}{TRASH_RESTORE_COLLISION_SUFFIX}.{count}{tail}"),
    });
    std::iter::once(name.to_owned()).chain(numbered)
}

/// Removes the folders a restore or a delete emptied, up to the trash itself.
fn prune(folder: &Path, bin: &Path) {
    let emptied = folder
        .ancestors()
        .take_while(|ancestor| *ancestor != bin && ancestor.starts_with(bin));
    for ancestor in emptied {
        if fs::remove_dir(ancestor).is_err() {
            break;
        }
    }
}

/// Puts a trashed photo back in the folder it came from, with its edit files.
pub(crate) fn restore(item: &Path, root: &Path) -> Result<PathBuf, String> {
    let inside = inside_trash(item, root)?;
    let original = origin::recorded(item).unwrap_or_else(|| inside.join(name_of(item)));
    let folder = root.join(original.parent().unwrap_or(Path::new("")));
    let real_root = fs::canonicalize(root).map_err(|error| error.to_string())?;
    let reaches_outside = folder
        .ancestors()
        .find_map(|ancestor| fs::canonicalize(ancestor).ok())
        .is_none_or(|nearest| !nearest.starts_with(&real_root));
    if reaches_outside {
        return Err(format!("{} is outside the saved folder", folder.display()));
    }
    let name = name_of(&original);
    let numbered = name != name_of(item);
    let landed = restored_names(&name)
        .enumerate()
        .map(|(attempt, candidate)| {
            let renamed = (attempt > 0 || numbered).then_some(candidate.as_str());
            relocate(item, &folder, renamed, Transfer::Move, Collision::Fail)
        })
        .find(|landed| !matches!(landed, Err(Refused::Taken(_))))
        .unwrap_or_else(|| Err(Refused::Taken(name.clone())))
        .map_err(|refused| refused.to_string())?;
    for line in &landed.left_behind {
        diag::log(format!("restore: {line}"));
    }
    if item.symlink_metadata().is_ok() {
        // The copy landed but the trashed file couldn't be removed: it keeps its date and
        // is hidden as restored, so it ages out instead of being restored twice.
        let restored = item.with_file_name(format!("{}{RESTORED}{}", name_of(item), Day::today()));
        let _ = fs::create_dir(restored);
    } else {
        unmark(item);
        origin::forget(item);
        if let Some(emptied) = item.parent() {
            prune(emptied, &folder_of(root));
        }
    }
    Ok(landed.photo)
}

/// Deletes a trashed photo for good, with the edit files nothing else in the trash reads.
pub(crate) fn delete(item: &Path, root: &Path) -> Result<(), String> {
    inside_trash(item, root)?;
    let folder = item.parent().ok_or("no folder")?;
    fs::remove_file(item).map_err(|error| error.to_string())?;
    if let (Some(stem), Ok(names)) = (sidecar_stem(&name_of(item)), file_names(folder)) {
        for edit in edit_files(&stem, &names).taken {
            let _ = fs::remove_file(folder.join(edit));
        }
    }
    unmark(item);
    origin::forget(item);
    prune(folder, &folder_of(root));
    Ok(())
}

/// The once-a-launch sweep of every saved folder that has a trash.
pub(crate) fn sweep_all(roots: &[PathBuf]) {
    for root in roots.iter().filter(|root| folder_of(root).is_dir()) {
        let removed = sweep(root, Day::today());
        if removed > 0 {
            diag::log(format!("trash: swept {removed} from {}", root.display()));
        }
    }
}

/// Deletes what has been in the trash more than [`DAYS_KEPT`] whole days, then the
/// markers and sidecars left with no photo. An item with no date stays.
pub(crate) fn sweep(root: &Path, today: Day) -> usize {
    let expired = |since: Day| since.days_until(today) > DAYS_KEPT;
    let aged_out = entries(root)
        .into_iter()
        .filter(|entry| entry.item.day.or(entry.restored).is_some_and(expired))
        .filter(|entry| delete(&entry.item.path, root).is_ok())
        .count();
    let orphaned = walk(&folder_of(root))
        .into_iter()
        .map(|listing| {
            let markers = listing
                .markers
                .iter()
                .filter(|name| {
                    marker(name)
                        .is_some_and(|found| !listing.files.iter().any(|file| file == found.item))
                })
                .filter(|name| fs::remove_dir(listing.folder.join(name)).is_ok())
                .count();
            let records = listing
                .files
                .iter()
                .filter(|name| origin::is_record(name))
                .filter(|name| {
                    let item = &name[..name.len() - TRASH_ORIGINAL_PATH_SUFFIX.len()];
                    !listing.files.iter().any(|file| file == item)
                })
                .filter(|name| fs::remove_file(listing.folder.join(name)).is_ok())
                .count();
            let read: BTreeSet<String> = listing
                .files
                .iter()
                .filter(|name| owns_edits(name))
                .filter_map(|name| sidecar_stem(name))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .flat_map(|stem| {
                    let files = edit_files(&stem, &listing.files);
                    files.taken.into_iter().chain(files.shared)
                })
                .collect();
            let sidecars = listing
                .files
                .iter()
                .filter(|name| is_sidecar(name) && !read.contains(*name))
                .map(|name| listing.folder.join(name))
                .filter(|sidecar| {
                    fs::metadata(sidecar)
                        .and_then(|found| found.modified())
                        .is_ok_and(|modified| expired(Day::of(modified)))
                })
                .filter(|sidecar| fs::remove_file(sidecar).is_ok())
                .count();
            (listing.folder, markers + records + sidecars)
        })
        .collect::<BTreeMap<_, _>>();
    let bin = folder_of(root);
    for folder in orphaned.keys().rev() {
        prune(folder, &bin);
    }
    aged_out + orphaned.values().sum::<usize>()
}
