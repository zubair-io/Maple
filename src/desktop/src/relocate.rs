//! Moving or renaming a photo, as the Mac app's `LocalFileOperations.relocate` does for a
//! local folder (docs/xmp-canonical-format.md § "Moving, renaming and trashing a photo"):
//! the photo lands under a name nothing holds, with the edit files only it reads. Edits
//! another photo of the same name still reads are copied and stay. Nothing is ever
//! replaced, and a step that fails leaves a duplicate behind, never a missing file.
use std::{
    fmt, fs, io,
    path::{Path, PathBuf},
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
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn same_file(a: &Path, b: &Path) -> bool {
    same_file::is_same_file(a, b).unwrap_or(false)
}

fn identical(a: &Path, b: &Path) -> bool {
    let same_size = || Some(fs::metadata(a).ok()?.len() == fs::metadata(b).ok()?.len());
    same_file(a, b)
        || (same_size() == Some(true)
            && matches!((fs::read(a), fs::read(b)), (Ok(a), Ok(b)) if a == b))
}

/// What follows `stem` in `name`, in the name's own spelling.
fn tail_of<'a>(name: &'a str, stem: &str) -> Option<&'a str> {
    let folded = key(name);
    let tail = folded.strip_prefix(&key(stem))?;
    name.char_indices()
        .map(|(start, _)| &name[start..])
        .find(|candidate| key(candidate) == tail)
}

/// Moves `source` into `folder`, under `name` when one is given.
pub(crate) fn relocate(
    source: &Path,
    folder: &Path,
    name: Option<&str>,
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
    let target = folder.join(name);
    // Where names ignore case the new spelling is the photo itself, not a taken name.
    let respelled = same_folder
        && key(name) == key(&source_name)
        && !beside.iter().any(|listed| listed == name)
        && same_file(source, &target);
    if respelled {
        return respell(source, &target, &beside);
    }
    let there = if same_folder {
        beside.clone()
    } else {
        file_names(folder).map_err(failed)?
    };
    if target.symlink_metadata().is_ok() {
        return Err(Refused::Taken(name.to_owned()));
    }
    let edits = edits_to_carry(source, &target, same_folder, &beside, &there)?;
    carry(source, &target, &edits)
}

/// The photo's edit files paired with their new names; refused when a new name is held
/// by anything but the same bytes, or when the new stem already has edits of its own.
fn edits_to_carry(
    source: &Path,
    target: &Path,
    same_folder: bool,
    beside: &[String],
    there: &[String],
) -> Result<Vec<Edit>, Refused> {
    let (from, folder) = (source.parent(), target.parent());
    let (Some(from), Some(folder)) = (from, folder) else {
        return Ok(Vec::new());
    };
    let target_name = name_of(target);
    let stem = sidecar_stem(&name_of(source));
    let new_stem = sidecar_stem(&target_name);
    let own = stem
        .as_deref()
        .map(|stem| edit_files(stem, beside))
        .unwrap_or_default();
    let listed: Vec<(&String, bool)> = own
        .taken
        .iter()
        .map(|name| (name, false))
        .chain(own.shared.iter().map(|name| (name, true)))
        .collect();
    let (Some(stem), Some(new_stem)) = (stem.as_deref(), new_stem.as_deref()) else {
        return if listed.is_empty() {
            Ok(Vec::new())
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
        there
            .iter()
            .find(|listed| key(listed) == key(landing))
            .map(|listed| folder.join(listed))
    };
    let anothers_sidecar = |landing: &str| {
        there
            .iter()
            .filter(|owner| owns_edits(owner) && key(owner) != key(&target_name))
            .any(|owner| sidecar_name(owner).is_some_and(|sidecar| key(&sidecar) == key(landing)))
    };
    let edits = listed
        .iter()
        .map(|&(name, stays)| {
            let tail = tail_of(name, stem)
                .ok_or_else(|| Refused::Failed(format!("{name} can't follow the photo")))?;
            let landing = format!("{new_stem}{tail}");
            let (from, to) = (from.join(name), folder.join(&landing));
            // An extension-only rename maps the sidecar onto itself: it is left alone.
            if same_folder && (landing == *name || same_file(&from, &to)) {
                return Ok(None);
            }
            let joins = match held(&landing) {
                Some(holder) if identical(&from, &holder) => true,
                Some(_) => return Err(Refused::Taken(landing)),
                None if key(tail) != ".xmp" && anothers_sidecar(&landing) => {
                    return Err(Refused::Taken(landing))
                }
                None => false,
            };
            Ok(Some(Edit {
                from,
                to,
                stays,
                joins,
            }))
        })
        .filter_map(Result::transpose)
        .collect::<Result<Vec<Edit>, Refused>>()?;
    let not_ours: Vec<String> = there
        .iter()
        .filter(|name| !same_folder || !listed.iter().any(|(own, _)| own == name))
        .cloned()
        .collect();
    let waiting = edit_files(new_stem, &not_ours);
    let unclaimed = waiting.taken.iter().chain(&waiting.shared).find(|name| {
        !edits
            .iter()
            .any(|edit| key(&name_of(&edit.to)) == key(name))
    });
    match unclaimed {
        Some(name) => Err(Refused::Taken(name.clone())),
        None => Ok(edits),
    }
}

/// Edit files land first and the photo last, so a failure withdraws what landed and
/// every original is still in place. Originals go only after everything has landed.
fn carry(source: &Path, target: &Path, edits: &[Edit]) -> Result<Relocated, Refused> {
    let mut landed: Vec<&Path> = Vec::new();
    let arriving = edits
        .iter()
        .filter(|edit| !edit.joins)
        .map(|edit| (edit.from.as_path(), edit.to.as_path(), edit.stays))
        .chain(std::iter::once((source, target, false)));
    for (from, to, copied) in arriving {
        if let Err(refused) = place(from, to, copied) {
            for path in landed {
                let _ = fs::remove_file(path);
            }
            return Err(refused);
        }
        landed.push(to);
    }
    let photo_left = fs::remove_file(source)
        .err()
        .map(|error| format!("{}: {error}", name_of(source)));
    let edits_left = edits.iter().filter(|edit| !edit.stays).filter_map(|edit| {
        if !identical(&edit.from, &edit.to) {
            return Some(format!("{}: changed while moving", name_of(&edit.from)));
        }
        fs::remove_file(&edit.from)
            .err()
            .map(|error| format!("{}: {error}", name_of(&edit.from)))
    });
    Ok(Relocated {
        photo: target.to_path_buf(),
        left_behind: photo_left.into_iter().chain(edits_left).collect(),
    })
}

/// Puts `from`'s bytes at `to` only if nothing is there. A hard link does it at once on
/// one volume; a file that stays behind, or a volume without links, gets a checked copy.
fn place(from: &Path, to: &Path, copied: bool) -> Result<(), Refused> {
    if !copied {
        match fs::hard_link(from, to) {
            Ok(()) => return Ok(()),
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
    published.inspect_err(|_| {
        let _ = fs::remove_file(&staged);
    })
}

/// A copy beside `to` under a `.tmp.` name the listings skip, with the original's
/// modified time, so caches keyed on it still hold.
fn staged_copy(from: &Path, to: &Path) -> Result<PathBuf, Refused> {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.subsec_nanos());
    let staged = to.with_file_name(format!(
        "{}.tmp.{}-{unique:08x}",
        name_of(to),
        std::process::id()
    ));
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
