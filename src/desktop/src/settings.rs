//! Per-device settings in one JSON file. Every write reloads first, so a long-lived
//! caller never writes a stale copy over a field another part of the app changed.
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
};

use serde::{Deserialize, Serialize};

const FILE_NAME: &str = "desktop-settings.json";

/// Updates run one at a time, so two quick ones can't both read the old file, and each
/// writes its own temporary file, so neither renames the other's half-written copy.
static UPDATES: Mutex<()> = Mutex::new(());
static TEMPORARIES: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub last_folder: Option<PathBuf>,
    /// The sidebar's top-level folders, in the order they were added.
    pub folders: Vec<PathBuf>,
    /// The View menu's choices, kept for each folder they were made in.
    pub folder_views: BTreeMap<String, FolderView>,
    /// Whether Preview opens with its Info panel; the Mac opens it unless closed.
    pub preview_info_open: Option<bool>,
    /// Whether the folders sidebar shows; it does unless hidden.
    pub sidebar_visible: Option<bool>,
    /// Whether a RAW and its JPEG show as one tile; they do unless turned off.
    pub stack_raw_jpeg: Option<bool>,
    /// The grid's thumbnail size, as its narrowest tile edge; medium unless chosen.
    pub thumbnail_size: Option<u32>,
}

impl Settings {
    /// How `folder` was last shown. Views saved while Windows folders were remembered in
    /// their `\\?\` spelling are still found.
    pub fn view_of(&self, folder: &Path) -> Option<&FolderView> {
        self.folder_views
            .get(folder.to_string_lossy().as_ref())
            .or_else(|| {
                self.folder_views
                    .iter()
                    .find(|(saved, _)| crate::folders::plain(Path::new(saved)) == folder)
                    .map(|(_, view)| view)
            })
    }
}

/// How one folder is shown: the sort and group keys the shared browse code reads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FolderView {
    pub sort: String,
    pub ascending: bool,
    pub group: String,
    pub list: bool,
}

impl Default for FolderView {
    fn default() -> Self {
        Self {
            sort: "captured".to_owned(),
            ascending: true,
            group: "day".to_owned(),
            list: false,
        }
    }
}

pub struct SettingsStore {
    path: PathBuf,
}

/// `MAPLE_SETTINGS_DIR` overrides the per-user folder, so a benchmark or test starts clean.
pub fn settings_folder() -> Option<PathBuf> {
    if let Some(folder) = std::env::var_os("MAPLE_SETTINGS_DIR") {
        return Some(PathBuf::from(folder));
    }
    let home = || std::env::var_os("HOME").map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        home().map(|home| home.join("Library/Application Support"))
    } else if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| home().map(|home| home.join(".config")))
    };
    base.map(|base| base.join("Maple"))
}

/// Maple's per-user folder for the diagnostic log. What is derived from photos is kept in
/// the `.maple` folder beside them, never here.
pub fn cache_folder() -> Option<PathBuf> {
    let home = || std::env::var_os("HOME").map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        home().map(|home| home.join("Library/Caches"))
    } else if cfg!(target_os = "windows") {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| home().map(|home| home.join(".cache")))
    };
    base.map(|base| base.join("Maple"))
}

/// Deletes the thumbnails and rename indexes earlier versions kept per user (#6969).
pub fn remove_retired_caches(cache: &Path) {
    for name in ["desktop-thumbs", "desktop-folders"] {
        match std::fs::remove_dir_all(cache.join(name)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                crate::diag::log(format!("retired cache {name}: {error}"));
            }
            _ => {}
        }
    }
}

impl SettingsStore {
    pub fn in_folder(folder: &Path) -> Self {
        Self {
            path: folder.join(FILE_NAME),
        }
    }

    /// A missing or unreadable file reads as the defaults; the next update rewrites it.
    pub fn load(&self) -> Settings {
        fs::read_to_string(&self.path)
            .ok()
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default()
    }

    pub fn update(&self, change: impl FnOnce(&mut Settings)) -> std::io::Result<Settings> {
        let _one_at_a_time = UPDATES
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut settings = self.load();
        change(&mut settings);
        let json = serde_json::to_string_pretty(&settings).map_err(std::io::Error::other)?;
        let folder = self
            .path
            .parent()
            .ok_or_else(|| std::io::Error::other("settings path has no folder"))?;
        fs::create_dir_all(folder)?;
        let temporary = self.path.with_extension(format!(
            "json.{}-{}.tmp",
            std::process::id(),
            TEMPORARIES.fetch_add(1, Ordering::Relaxed)
        ));
        let mut file = fs::File::create(&temporary)?;
        file.write_all(json.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temporary, &self.path)?;
        Ok(settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folders_view_is_found_under_the_path_it_was_saved_with() {
        let saved = |folder: &str| Settings {
            folder_views: BTreeMap::from([(
                folder.to_owned(),
                FolderView {
                    list: true,
                    ..FolderView::default()
                },
            )]),
            ..Settings::default()
        };
        let photos = Path::new(r"C:\Photos");
        assert!(saved(r"C:\Photos").view_of(photos).is_some());
        assert!(saved(r"C:\Other").view_of(photos).is_none());
        assert_eq!(
            saved(r"\\?\C:\Photos").view_of(photos).is_some(),
            cfg!(windows)
        );
    }

    fn store(name: &str) -> (PathBuf, SettingsStore) {
        let folder = std::env::temp_dir().join(format!(
            "maple-desktop-settings-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&folder);
        let store = SettingsStore::in_folder(&folder);
        (folder, store)
    }

    #[test]
    fn a_missing_file_reads_as_defaults_and_an_update_creates_it() {
        let (folder, store) = store("create");
        assert_eq!(store.load(), Settings::default());
        store
            .update(|settings| settings.last_folder = Some("/photos".into()))
            .unwrap();
        assert_eq!(store.load().last_folder, Some(PathBuf::from("/photos")));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn an_update_keeps_fields_written_by_another_owner_since_it_loaded() {
        let (folder, store) = store("reload");
        let stale = store.load();
        let other = SettingsStore::in_folder(&folder);
        other
            .update(|settings| settings.last_folder = Some("/elsewhere".into()))
            .unwrap();
        let written = store.update(|_| {}).unwrap();
        assert_ne!(written, stale);
        assert_eq!(written.last_folder, Some(PathBuf::from("/elsewhere")));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn unknown_and_malformed_content_falls_back_to_defaults() {
        let (folder, store) = store("malformed");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(FILE_NAME), "{ not json").unwrap();
        assert_eq!(store.load(), Settings::default());
        fs::write(folder.join(FILE_NAME), r#"{"future_field": 3}"#).unwrap();
        assert_eq!(store.load(), Settings::default());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn only_the_retired_caches_are_removed() {
        let cache = tempfile::tempdir().unwrap();
        for name in ["desktop-thumbs", "desktop-folders", "Presets"] {
            fs::create_dir_all(cache.path().join(name)).unwrap();
            fs::write(cache.path().join(name).join("kept"), "x").unwrap();
        }
        remove_retired_caches(cache.path());
        remove_retired_caches(cache.path());
        let left: Vec<_> = fs::read_dir(cache.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left, ["Presets"]);
    }

    #[test]
    fn concurrent_updates_all_land() {
        let (folder, store) = store("concurrent");
        let store = std::sync::Arc::new(store);
        let threads: Vec<_> = (0..8)
            .map(|n| {
                let store = store.clone();
                std::thread::spawn(move || {
                    store
                        .update(|settings| {
                            settings.last_folder = Some(PathBuf::from(n.to_string()))
                        })
                        .unwrap()
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        let last = store.load().last_folder;
        let leftovers = fs::read_dir(&folder).unwrap().count();
        fs::remove_dir_all(&folder).unwrap();
        assert!(last.is_some());
        assert_eq!(leftovers, 1);
    }
}
