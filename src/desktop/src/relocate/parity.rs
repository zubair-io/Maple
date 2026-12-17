//! Replays the shared file-operations corpus (`test-fixtures/file-operations/cases.json`)
//! that the API, Apple and Windows runners replay too: the same starting tree and the
//! same operation must leave the same tree. A case this runner can't run is skipped out
//! loud, by name, with the reason.
use std::{
    fs,
    path::{Path, PathBuf},
};

use raw_core::filename::validate_filename;
use serde::Deserialize;

use super::{relocate, Collision, Transfer};

const CORPUS: &str = include_str!("../../../../test-fixtures/file-operations/cases.json");
const SCHEMA_VERSION: u32 = 1;
const RUNNER: &str = "desktop";

#[derive(Deserialize, Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct File {
    path: String,
    content: String,
}

#[derive(Deserialize)]
struct Symlink {
    path: String,
    target: String,
}

#[derive(Deserialize, Default)]
struct Setup {
    #[serde(default)]
    files: Vec<File>,
    #[serde(default)]
    symlinks: Vec<Symlink>,
}

#[derive(Deserialize)]
struct Fault {
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Operation {
    source: Option<String>,
    dest_dir: Option<String>,
    dest_basename: Option<String>,
    mode: Option<String>,
    collision: Option<String>,
    fault: Option<Fault>,
    folder_path: Option<String>,
    new_name: Option<String>,
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Expected {
    outcome: Option<String>,
    renamed_on_collision: Option<bool>,
    tree: Option<Vec<File>>,
    valid: Option<bool>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    kind: String,
    platforms: Option<Vec<String>>,
    #[serde(default)]
    requires: Vec<String>,
    #[serde(default)]
    setup: Setup,
    #[serde(default)]
    operation: Operation,
    expected: Expected,
}

#[derive(Deserialize)]
struct Corpus {
    schema_version: u32,
    cases: Vec<Case>,
}

fn corpus() -> Corpus {
    let corpus: Corpus = serde_json::from_str(CORPUS).expect("cases.json matches the schema");
    assert_eq!(
        corpus.schema_version, SCHEMA_VERSION,
        "cases.json and this runner have drifted apart"
    );
    corpus
}

fn at(root: &Path, relative: &str) -> PathBuf {
    relative
        .split('/')
        .filter(|part| !part.is_empty())
        .fold(root.to_path_buf(), |path, part| path.join(part))
}

fn folds_case(root: &Path) -> bool {
    fs::write(root.join("case-probe"), "x").is_ok() && root.join("CASE-PROBE").exists() && {
        let _ = fs::remove_file(root.join("case-probe"));
        true
    }
}

#[cfg(unix)]
fn set_writable(folder: &Path, writable: bool) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let mode = if writable { 0o755 } else { 0o555 };
    fs::set_permissions(folder, fs::Permissions::from_mode(mode)).is_ok()
}

#[cfg(not(unix))]
fn set_writable(_folder: &Path, _writable: bool) -> bool {
    false
}

/// Whether a folder made read-only really refuses a new file here: it doesn't for root.
fn blocks_writes(root: &Path) -> bool {
    let probe = root.join("permission-probe");
    let blocked = fs::create_dir(&probe).is_ok()
        && set_writable(&probe, false)
        && fs::write(probe.join("file"), "x").is_err();
    set_writable(&probe, true);
    let _ = fs::remove_dir_all(&probe);
    blocked
}

#[cfg(unix)]
fn link(target: &Path, path: &Path) -> bool {
    std::os::unix::fs::symlink(target, path).is_ok()
}

#[cfg(not(unix))]
fn link(_target: &Path, _path: &Path) -> bool {
    false
}

fn missing_capability(case: &Case, root: &Path) -> Option<String> {
    if let Some(platforms) = &case.platforms {
        if !platforms.iter().any(|platform| platform == RUNNER) {
            return Some(format!("platforms {platforms:?} leave out {RUNNER}"));
        }
    }
    case.requires
        .iter()
        .find_map(|capability| match capability.as_str() {
            "symlinks" if cfg!(unix) => None,
            "case-insensitive-fs" if folds_case(root) => None,
            "case-insensitive-fs" => Some("the temp volume keeps case apart".to_owned()),
            "posix-permissions" if blocks_writes(root) => None,
            "posix-permissions" => Some("a read-only folder doesn't refuse writes here".into()),
            other => Some(format!("no capability \"{other}\"")),
        })
}

fn tree(root: &Path) -> Vec<File> {
    fn walk(root: &Path, folder: &Path, found: &mut Vec<File>) {
        let Ok(entries) = fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let top_level_cache = folder == root && name == ".maple";
            if path.is_dir() && !path.is_symlink() && !top_level_cache {
                walk(root, &path, found);
            } else if path.is_file() && !path.is_symlink() && !name.contains(".tmp.") {
                let relative = path.strip_prefix(root).unwrap_or(&path);
                found.push(File {
                    path: relative
                        .components()
                        .map(|part| part.as_os_str().to_string_lossy())
                        .collect::<Vec<_>>()
                        .join("/"),
                    content: fs::read_to_string(&path).unwrap_or_else(|_| "<binary>".into()),
                });
            }
        }
    }
    let mut found = Vec::new();
    walk(root, root, &mut found);
    found.sort();
    found
}

fn assert_tree(case: &Case, root: &Path) {
    if let Some(expected) = &case.expected.tree {
        let mut expected = expected.clone();
        expected.sort();
        assert_eq!(tree(root), expected, "{}: resulting file tree", case.name);
    }
}

fn build(case: &Case, root: &Path) {
    for file in &case.setup.files {
        let path = at(root, &file.path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, &file.content).unwrap();
    }
    for symlink in &case.setup.symlinks {
        assert!(
            link(&at(root, &symlink.target), &at(root, &symlink.path)),
            "{}: symlink {}",
            case.name,
            symlink.path
        );
    }
}

/// The policies the Apple runner knows; the API's own Skip and Keep Both are not here.
fn policy(case: &Case) -> Result<(Transfer, Collision), String> {
    let operation = &case.operation;
    let mode = match operation.mode.as_deref() {
        Some("copy") => Transfer::Copy,
        _ => Transfer::Move,
    };
    match operation.collision.as_deref() {
        Some("fail") => Ok((mode, Collision::Fail)),
        Some("auto-suffix") => Ok((mode, Collision::AutoSuffix)),
        Some("replace") => Ok((mode, Collision::Replace)),
        other => Err(format!(
            "no collision policy {other:?} in the desktop shell"
        )),
    }
}

fn run_relocate(case: &Case, root: &Path) {
    build(case, root);
    let operation = &case.operation;
    let source = at(root, operation.source.as_deref().unwrap());
    let folder = at(root, operation.dest_dir.as_deref().unwrap_or(""));
    let locked = operation
        .fault
        .as_ref()
        .filter(|fault| fault.kind == "readonly-source-dir")
        .and_then(|_| source.parent());
    if let Some(folder) = locked {
        assert!(
            set_writable(folder, false),
            "{}: lock the source",
            case.name
        );
    }
    let (mode, collision) = policy(case).unwrap();
    let requested = operation.dest_basename.as_deref();
    let outcome = relocate(&source, &folder, requested, mode, collision);
    if let Some(folder) = locked {
        set_writable(folder, true);
    }
    let reached = if outcome.is_ok() {
        "relocated"
    } else {
        "error"
    };
    assert_eq!(
        Some(reached),
        case.expected.outcome.as_deref(),
        "{}: outcome ({outcome:?})",
        case.name
    );
    if let (Ok(relocated), Some(renamed)) = (&outcome, case.expected.renamed_on_collision) {
        let asked = requested.map_or_else(|| source.file_name(), |name| Some(name.as_ref()));
        assert_eq!(
            relocated.photo.file_name() != asked,
            renamed,
            "{}: renamed on collision",
            case.name
        );
    }
    assert_tree(case, root);
}

fn run_folder_rename(case: &Case, root: &Path) {
    build(case, root);
    let operation = &case.operation;
    let folder = at(root, operation.folder_path.as_deref().unwrap());
    let outcome = crate::folder_naming::rename(&folder, operation.new_name.as_deref().unwrap());
    let reached = if outcome.is_ok() {
        "relocated"
    } else {
        "error"
    };
    assert_eq!(
        Some(reached),
        case.expected.outcome.as_deref(),
        "{}: outcome ({outcome:?})",
        case.name
    );
    assert_tree(case, root);
}

#[test]
fn the_shared_corpus_leaves_the_same_trees_here() {
    let ran = corpus()
        .cases
        .iter()
        .filter(|case| matches!(case.kind.as_str(), "relocate" | "folder-rename"))
        .filter(|case| {
            let root = tempfile::tempdir().unwrap();
            let skipped = missing_capability(case, root.path()).or_else(|| {
                (case.kind == "relocate")
                    .then(|| policy(case).err())
                    .flatten()
            });
            match skipped {
                Some(reason) => {
                    eprintln!("SKIPPED {}: {reason}", case.name);
                    false
                }
                None => {
                    if case.kind == "relocate" {
                        run_relocate(case, root.path());
                    } else {
                        run_folder_rename(case, root.path());
                    }
                    true
                }
            }
        })
        .count();
    assert!(ran >= 18, "only {ran} corpus cases ran");
}

#[test]
fn the_shared_corpus_accepts_and_refuses_the_same_names() {
    let cases = corpus().cases;
    let names: Vec<&Case> = cases
        .iter()
        .filter(|case| case.kind == "name-validation")
        .collect();
    assert!(!names.is_empty());
    for case in names {
        let name = case.operation.name.as_deref().unwrap();
        assert_eq!(
            Some(validate_filename(name).is_ok()),
            case.expected.valid,
            "{}: {name:?}",
            case.name
        );
    }
}
