//! Moving or renaming a photo, as the Mac app's `LocalFileOperations.relocate` does for a
//! local folder (docs/xmp-canonical-format.md § "Moving, renaming and trashing a photo"):
//! the photo lands under a name nothing holds, with the edit files only it reads. Edits
//! another photo of the same name still reads are copied and stay. Nothing is replaced
//! unless a Replace was asked for, and a step that fails leaves a duplicate behind,
//! never a missing file.
use std::{
    fmt, fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use raw_core::filename::validate_filename;

use crate::trash::{edit_files, file_names, key, owns_edits, sidecar_name, sidecar_stem};

#[derive(Debug)]
pub(crate) enum Refused {
    Missing(String),
    InvalidName(String),
    SameFile,
    Taken(String),
    Failed(String),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Missing(name) => write!(f, "\u{201c}{name}\u{201d} is no longer there."),
            Refused::InvalidName(name) => write!(f, "\u{201c}{name}\u{201d} is not a valid name."),
            Refused::SameFile => f.write_str("That is already its name."),
            Refused::Taken(name) => write!(f, "\u{201c}{name}\u{201d} already exists."),
            Refused::Failed(reason) => f.write_str(reason),
        }
    }
}

fn failed(error: io::Error) -> Refused {
    Refused::Failed(error.to_string())
}

#[derive(Debug)]
pub(crate) struct Relocated {
    pub photo: PathBuf,
    /// One line per file still at the old place although its copy landed.
    pub left_behind: Vec<String>,
}

/// An edit file on its way to the photo's new name.
struct Edit {
    from: PathBuf,
    to: PathBuf,
    /// Another photo still reads it: the new name gets a copy.
    stays: bool,
    /// The new name already holds these exact bytes, so nothing is copied.
    joins: bool,
    /// A Replace swaps it in over the sidecar the displaced photo alone read.
    replaces: bool,
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn same_file(a: &Path, b: &Path) -> bool {
    same_file::is_same_file(a, b).unwrap_or(false)
}

pub(crate) fn identical(a: &Path, b: &Path) -> bool {
    let same_size = || Some(fs::metadata(a).ok()?.len() == fs::metadata(b).ok()?.len());
    same_file(a, b)
        || (same_size() == Some(true)
            && matches!((fs::read(a), fs::read(b)), (Ok(a), Ok(b)) if a == b))
}

/// What follows `stem` in `name`, in the name's own spelling.
pub(crate) fn tail_of<'a>(name: &'a str, stem: &str) -> Option<&'a str> {
    let folded = key(name);
    let tail = folded.strip_prefix(&key(stem))?;
    name.char_indices()
        .map(|(start, _)| &name[start..])
        .find(|candidate| key(candidate) == tail)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Transfer {
    Move,
    Copy,
}

/// What happens when the name is taken in the folder the photo is going to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Collision {
    Fail,
    /// The next free `name.N.ext`: the Mac's Keep Both.
    AutoSuffix,
    Replace,
}

const FREE_NAME_ATTEMPTS: usize = 1000;

/// Moves or copies `source` into `folder`, under `name` when one is given.
pub(crate) fn relocate(
    source: &Path,
    folder: &Path,
    name: Option<&str>,
    mode: Transfer,
    collision: Collision,
) -> Result<Relocated, Refused> {
    let source_name = name_of(source);
    let from = source
        .parent()
        .filter(|_| fs::metadata(source).is_ok_and(|found| found.is_file()))
        .ok_or_else(|| Refused::Missing(source_name.clone()))?;
    if let Some(name) = name {
        validate_filename(name).map_err(|_| Refused::InvalidName(name.to_owned()))?;
    }
    let name = name.unwrap_or(&source_name);
    let same_folder = matches!(
        (fs::canonicalize(from), fs::canonicalize(folder)),
        (Ok(from), Ok(folder)) if from == folder
    );
    let folder = if same_folder { from } else { folder };
    if same_folder && name == source_name {
        return Err(Refused::SameFile);
    }
    fs::create_dir_all(folder).map_err(failed)?;
    let beside: Vec<String> = file_names(from)
        .map_err(failed)?
        .into_iter()
        .filter(|listed| *listed != source_name)
        .collect();
    // Where names ignore case the new spelling is the photo itself, not a taken name.
    let respelled = same_folder
        && key(name) == key(&source_name)
        && !beside.iter().any(|listed| listed == name)
        && same_file(source, &folder.join(name));
    if respelled {
        return match mode {
            Transfer::Move => respell(source, &folder.join(name), &beside),
            Transfer::Copy => Err(Refused::SameFile),
        };
    }
    let there = if same_folder {
        beside.clone()
    } else {
        file_names(folder).map_err(failed)?
    };
    let places = Places {
        source,
        folder,
        same_folder,
        beside: &beside,
        there: &there,
    };
    let plan = match collision {
        Collision::AutoSuffix => free_names(name)
            .map(|candidate| places.plan(&candidate, false))
            .find(|plan| !matches!(plan, Err(Refused::Taken(_))))
            .unwrap_or_else(|| Err(Refused::Taken(name.to_owned())))?,
        Collision::Fail => places.plan(name, false)?,
        Collision::Replace => places.plan(name, true)?,
    };
    let moved = carry(source, mode, &plan)?;
    crate::shared_thumbs::relocated(source, mode, &moved.photo);
    Ok(moved)
}

/// `name`, then `stem.1.ext`, `stem.2.ext` and on, as the Mac's `CollisionResolver` counts.
fn free_names(name: &str) -> impl Iterator<Item = String> + '_ {
    let path = Path::new(name);
    let extension = path.extension().map(|found| found.to_string_lossy());
    let stem = match &extension {
        Some(extension) => &name[..name.len() - extension.len() - 1],
        None => name,
    };
    let numbered = (1..=FREE_NAME_ATTEMPTS).map(move |count| match &extension {
        Some(extension) => format!("{stem}.{count}.{extension}"),
        None => format!("{stem}.{count}"),
    });
    std::iter::once(name.to_owned()).chain(numbered)
}

/// Where the photo comes from and goes to, with both folders' listings.
struct Places<'a> {
    source: &'a Path,
    folder: &'a Path,
    same_folder: bool,
    beside: &'a [String],
    there: &'a [String],
}

/// Everything one relocate will put in place.
struct Plan {
    target: PathBuf,
    /// The photo already at the target, which a Replace takes the place of.
    displaces: bool,
    edits: Vec<Edit>,
    /// A sidecar a displaced photo leaves at the target with nothing left to read it.
    stale: Option<PathBuf>,
}

impl Places<'_> {
    /// Refused when `name`, or a name one of the photo's edit files needs, is held by
    /// anything but the same bytes, or when the new stem already has edits of its own.
    /// A Replace takes over the photo there and a sidecar only that photo read.
    fn plan(&self, name: &str, replace: bool) -> Result<Plan, Refused> {
        let target = self.folder.join(name);
        let displaces = match target.symlink_metadata() {
            Ok(found) if replace && found.is_dir() => {
                return Err(Refused::Failed(format!(
                    "\u{201c}{name}\u{201d} is a folder, which a photo can't replace."
                )))
            }
            Ok(_) if replace => true,
            Ok(_) => return Err(Refused::Taken(name.to_owned())),
            Err(_) => false,
        };
        let (Some(from), folder) = (self.source.parent(), self.folder) else {
            return Err(Refused::Missing(name_of(self.source)));
        };
        let stem = sidecar_stem(&name_of(self.source));
        let own = stem
            .as_deref()
            .map(|stem| edit_files(stem, self.beside))
            .unwrap_or_default();
        let listed: Vec<(&String, bool)> = own
            .taken
            .iter()
            .map(|name| (name, false))
            .chain(own.shared.iter().map(|name| (name, true)))
            .collect();
        let new_stem = sidecar_stem(name);
        let (Some(stem), Some(new_stem)) = (stem.as_deref(), new_stem.as_deref()) else {
            return if listed.is_empty() {
                Ok(Plan {
                    target,
                    displaces,
                    edits: Vec::new(),
                    stale: None,
                })
            } else {
                Err(Refused::Failed(
                    "The photo's edits can't follow a name with no file extension.".into(),
                ))
            };
        };
        let held = |landing: &str| {
            let exact = folder.join(landing);
            if exact.symlink_metadata().is_ok() {
                return Some(exact);
            }
            self.there
                .iter()
                .find(|listed| key(listed) == key(landing))
                .map(|listed| folder.join(listed))
        };
        let others = || {
            self.there
                .iter()
                .filter(|owner| owns_edits(owner) && key(owner) != key(name))
        };
        let anothers_sidecar = |landing: &str| {
            others().any(|owner| {
                sidecar_name(owner).is_some_and(|sidecar| key(&sidecar) == key(landing))
            })
        };
        let still_read = others()
            .any(|owner| sidecar_stem(owner).is_some_and(|other| key(&other) == key(new_stem)));
        let edits = listed
            .iter()
            .map(|&(listed_name, stays)| {
                let tail = tail_of(listed_name, stem).ok_or_else(|| {
                    Refused::Failed(format!("{listed_name} can't follow the photo"))
                })?;
                let landing = format!("{new_stem}{tail}");
                let (from, to) = (from.join(listed_name), folder.join(&landing));
                // An extension-only rename maps the sidecar onto itself: it is left alone.
                if self.same_folder && (landing == *listed_name || same_file(&from, &to)) {
                    return Ok(None);
                }
                let sidecar = key(tail) == ".xmp";
                // What already holds the name may spell it in another case: that file is
                // the one joined or replaced.
                let (to, joins, replaces) = match held(&landing) {
                    Some(holder) if identical(&from, &holder) => (holder, true, false),
                    Some(holder) if replace && sidecar && !still_read && holder.is_file() => {
                        (holder, false, true)
                    }
                    Some(_) => return Err(Refused::Taken(landing)),
                    None if !sidecar && anothers_sidecar(&landing) => {
                        return Err(Refused::Taken(landing))
                    }
                    None => (to, false, false),
                };
                Ok(Some(Edit {
                    from,
                    to,
                    stays,
                    joins,
                    replaces,
                }))
            })
            .filter_map(Result::transpose)
            .collect::<Result<Vec<Edit>, Refused>>()?;
        let not_ours: Vec<String> = self
            .there
            .iter()
            .filter(|name| !self.same_folder || !listed.iter().any(|(own, _)| own == name))
            .cloned()
            .collect();
        let waiting = edit_files(new_stem, &not_ours);
        let unclaimed: Vec<&String> = waiting
            .taken
            .iter()
            .chain(&waiting.shared)
            .filter(|name| {
                !edits
                    .iter()
                    .any(|edit| key(&name_of(&edit.to)) == key(name))
            })
            .collect();
        let lone_sidecar =
            |name: &&String| tail_of(name, new_stem).is_some_and(|tail| key(tail) == ".xmp");
        let stale = match unclaimed.as_slice() {
            [] => None,
            [sidecar] if displaces && lone_sidecar(sidecar) => {
                (!still_read).then(|| folder.join(sidecar))
            }
            [name, ..] => return Err(Refused::Taken((*name).clone())),
        };
        Ok(Plan {
            target,
            displaces,
            edits,
            stale,
        })
    }
}

/// What landed, and the file it took the place of, kept until everything has landed.
struct Landed<'a> {
    at: &'a Path,
    replaced: Option<PathBuf>,
}

fn withdraw(landed: Vec<Landed>) {
    for landed in landed.into_iter().rev() {
        let _ = match landed.replaced {
            Some(kept) => fs::rename(kept, landed.at),
            None => fs::remove_file(landed.at),
        };
    }
}

/// Edit files land first and the photo last, so a failure withdraws what landed, puts
/// back what was replaced, and every original is still in place. Originals go only
/// after everything has landed, and never on a copy.
fn carry(source: &Path, mode: Transfer, plan: &Plan) -> Result<Relocated, Refused> {
    let copying = mode == Transfer::Copy;
    let arriving = plan
        .edits
        .iter()
        .filter(|edit| !edit.joins)
        .map(|edit| {
            (
                edit.from.as_path(),
                edit.to.as_path(),
                edit.stays || copying,
                edit.replaces,
            )
        })
        .chain(std::iter::once((
            source,
            plan.target.as_path(),
            copying,
            plan.displaces,
        )));
    let mut landed: Vec<Landed> = Vec::new();
    for (from, to, copied, over) in arriving {
        match place(from, to, copied, over) {
            Ok(replaced) => landed.push(Landed { at: to, replaced }),
            Err(refused) => {
                withdraw(landed);
                return Err(refused);
            }
        }
    }
    if let Some(stale) = &plan.stale {
        if let Err(error) = fs::remove_file(stale) {
            withdraw(landed);
            return Err(failed(error));
        }
    }
    for kept in landed.into_iter().filter_map(|landed| landed.replaced) {
        let _ = fs::remove_file(kept);
    }
    let left_behind = match mode {
        Transfer::Copy => Vec::new(),
        Transfer::Move => {
            let photo_left = fs::remove_file(source)
                .err()
                .map(|error| format!("{}: {error}", name_of(source)));
            let edits_left = plan
                .edits
                .iter()
                .filter(|edit| !edit.stays)
                .filter_map(|edit| {
                    if !identical(&edit.from, &edit.to) {
                        return Some(format!("{}: changed while moving", name_of(&edit.from)));
                    }
                    fs::remove_file(&edit.from)
                        .err()
                        .map(|error| format!("{}: {error}", name_of(&edit.from)))
                });
            photo_left.into_iter().chain(edits_left).collect()
        }
    };
    Ok(Relocated {
        photo: plan.target.clone(),
        left_behind,
    })
}

/// A name beside `to` that the listings skip, as every stack's relocate stages its files.
fn staging_name(to: &Path) -> PathBuf {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let clock = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.subsec_nanos());
    let unique = clock.wrapping_add(COUNT.fetch_add(1, Ordering::Relaxed));
    to.with_file_name(format!(
        "{}.tmp.{}-{unique:08x}",
        name_of(to),
        std::process::id()
    ))
}

/// A second name for the same bytes where the volume has hard links, else a checked copy.
fn linked_or_copied(from: &Path, beside: &Path) -> Result<PathBuf, Refused> {
    let staged = staging_name(beside);
    match fs::hard_link(from, &staged) {
        Ok(()) => Ok(staged),
        Err(_) => staged_copy(from, beside),
    }
}

/// Puts `from`'s bytes at `to`. Unless it goes `over` what is there, it lands only if
/// nothing is: a hard link does that at once on one volume, and a file that stays
/// behind, or a volume without links, gets a checked copy. Going over swaps in one step
/// and hands back the replaced file under a staging name.
fn place(from: &Path, to: &Path, copied: bool, over: bool) -> Result<Option<PathBuf>, Refused> {
    if over {
        let staged = if copied {
            staged_copy(from, to)?
        } else {
            linked_or_copied(from, to)?
        };
        let swapped = linked_or_copied(to, to).and_then(|kept| {
            fs::rename(&staged, to)
                .map(|()| kept.clone())
                .map_err(|error| {
                    let _ = fs::remove_file(&kept);
                    failed(error)
                })
        });
        return swapped.map(Some).inspect_err(|_| {
            let _ = fs::remove_file(&staged);
        });
    }
    if !copied {
        match fs::hard_link(from, to) {
            Ok(()) => return Ok(None),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                return Err(Refused::Taken(name_of(to)))
            }
            Err(_) => {}
        }
    }
    let staged = staged_copy(from, to)?;
    let published = match fs::hard_link(&staged, to) {
        Ok(()) => fs::remove_file(&staged).or(Ok(())),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            Err(Refused::Taken(name_of(to)))
        }
        Err(_) if to.symlink_metadata().is_ok() => Err(Refused::Taken(name_of(to))),
        Err(_) => fs::rename(&staged, to).map_err(failed),
    };
    published.map(|()| None).inspect_err(|_| {
        let _ = fs::remove_file(&staged);
    })
}

/// A copy beside `to` under a staging name, with the original's modified time, so
/// caches keyed on it still hold.
fn staged_copy(from: &Path, to: &Path) -> Result<PathBuf, Refused> {
    let staged = staging_name(to);
    let copy = || -> io::Result<()> {
        let original = fs::metadata(from)?;
        let written = fs::copy(from, &staged)?;
        if written != original.len() {
            return Err(io::Error::other(format!(
                "{} was copied short",
                name_of(from)
            )));
        }
        if let (Ok(modified), Ok(file)) = (
            original.modified(),
            fs::File::options().write(true).open(&staged),
        ) {
            let _ = file.set_modified(modified);
        }
        Ok(())
    };
    copy().map(|()| staged.clone()).map_err(|error| {
        let _ = fs::remove_file(&staged);
        failed(error)
    })
}

/// A change of case only, where names ignore case: every file is renamed in place, and
/// a failure renames back what already moved.
fn respell(source: &Path, target: &Path, beside: &[String]) -> Result<Relocated, Refused> {
    let folder = source.parent().unwrap_or(Path::new(""));
    let stem = sidecar_stem(&name_of(source));
    let new_stem = sidecar_stem(&name_of(target));
    let edits: Vec<(PathBuf, PathBuf)> = match (stem, new_stem) {
        (Some(stem), Some(new_stem)) => {
            let own = edit_files(&stem, beside);
            own.taken
                .iter()
                .chain(&own.shared)
                .filter_map(|name| {
                    let landing = format!("{new_stem}{}", tail_of(name, &stem)?);
                    (landing != *name).then(|| (folder.join(name), folder.join(landing)))
                })
                .collect()
        }
        _ => Vec::new(),
    };
    let moves: Vec<(PathBuf, PathBuf)> = edits
        .into_iter()
        .chain(std::iter::once((
            source.to_path_buf(),
            target.to_path_buf(),
        )))
        .collect();
    for (done, (from, to)) in moves.iter().enumerate() {
        if let Err(error) = fs::rename(from, to) {
            for (from, to) in moves[..done].iter().rev() {
                let _ = fs::rename(to, from);
            }
            return Err(failed(error));
        }
    }
    Ok(Relocated {
        photo: target.to_path_buf(),
        left_behind: Vec::new(),
    })
}

#[cfg(test)]
mod parity;
#[cfg(test)]
mod tests;
