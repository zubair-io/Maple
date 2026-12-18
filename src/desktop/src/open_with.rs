//! What the shell takes from outside itself, as the WinUI app did (#2797): Explorer's
//! "Open with" list on Windows, and folders or photos dropped on the window.
//!
//! The registration is additive and per user: an `OpenWithProgids` entry for each type the
//! shell opens, never the type's default handler, so a double-click stays with whatever
//! the user chose until they pick Maple. It is written at every launch, which keeps the
//! command on the executable that is installed now.
use std::path::Path;

use gpui::{prelude::*, Context, ExternalPaths, Window};

use crate::{app::Browser, library};

/// The WinUI app's registry fallback used this name, so an upgrade takes its entries over.
#[cfg(any(windows, test))]
const PROG_ID: &str = "Maple.Exposure.Image";

/// Every extension the shell opens, lower case with its dot.
#[cfg(any(windows, test))]
fn extensions() -> Vec<String> {
    let mut all: Vec<String> = library::RASTER_EXTENSIONS
        .iter()
        .copied()
        .chain(rawler::decoders::supported_extensions().iter().copied())
        .map(|extension| format!(".{}", extension.to_ascii_lowercase()))
        .collect();
    all.sort();
    all.dedup();
    all
}

#[cfg(any(windows, test))]
fn command(executable: &Path) -> String {
    format!("\"{}\" \"%1\"", executable.display())
}

#[cfg(windows)]
fn write(executable: &Path) -> windows_registry::Result<()> {
    use windows_registry::{Type, CURRENT_USER};

    const NONE: Type = Type::Other(0);
    let program = CURRENT_USER.create(format!("Software\\Classes\\{PROG_ID}"))?;
    program.set_string("", "Maple Image")?;
    program
        .create("DefaultIcon")?
        .set_string("", format!("\"{}\",0", executable.display()))?;
    program
        .create("shell\\open\\command")?
        .set_string("", command(executable))?;
    for extension in extensions() {
        CURRENT_USER
            .create(format!("Software\\Classes\\{extension}\\OpenWithProgids"))?
            .set_bytes(PROG_ID, NONE, &[])?;
    }
    Ok(())
}

/// Whether the app runs from its Microsoft Store package, whose manifest declares the file
/// types instead: a packaged app's writes under `Software\Classes` never reach Explorer.
#[cfg(windows)]
fn packaged() -> bool {
    use windows_shell::Win32::{
        Foundation::APPMODEL_ERROR_NO_PACKAGE, Storage::Packaging::Appx::GetCurrentPackageFullName,
    };

    let mut length = 0;
    // SAFETY: a zero length with no buffer only asks for the name's length.
    unsafe { GetCurrentPackageFullName(&mut length, None) != APPMODEL_ERROR_NO_PACKAGE }
}

/// Lists Maple under Explorer's "Open with" for the running executable, off the UI thread.
#[cfg(windows)]
pub fn register() {
    if packaged() {
        return;
    }
    std::thread::spawn(|| {
        let written = std::env::current_exe()
            .map_err(|error| error.to_string())
            .and_then(|executable| write(&executable).map_err(|error| error.to_string()));
        if let Err(error) = written {
            crate::diag::log(format!("open with: not registered ({error})"));
        }
    });
}

#[cfg(not(windows))]
pub fn register() {}

/// What a drop opens: the first folder, or else the first photo the shell can show.
fn dropped(paths: &[std::path::PathBuf]) -> Option<&Path> {
    paths
        .iter()
        .find(|path| path.is_dir())
        .or_else(|| {
            paths
                .iter()
                .find(|path| path.is_file() && library::media_kind(path).is_some())
        })
        .map(std::path::PathBuf::as_path)
}

impl Browser {
    /// A folder dropped on the window joins the sidebar and opens; a photo opens in its
    /// folder, as `maple-desktop <photo>` does.
    pub(crate) fn drop_target(&self, root: gpui::Div, cx: &mut Context<Self>) -> gpui::Div {
        root.on_drop(
            cx.listener(|this, paths: &ExternalPaths, window: &mut Window, cx| {
                if this.grid_menu.asking() {
                    return;
                }
                match dropped(paths.paths()) {
                    Some(folder) if folder.is_dir() => this.pick(folder, window, cx),
                    Some(photo) => this.open_photo(photo, window, cx),
                    None => {}
                }
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_registration_names_every_type_once_and_quotes_the_command() {
        let all = extensions();
        assert!(all.contains(&".dng".to_owned()) && all.contains(&".jpg".to_owned()));
        assert!(all
            .iter()
            .all(|extension| extension.starts_with('.')
                && *extension == extension.to_ascii_lowercase()));
        assert_eq!(
            all.len(),
            all.iter().collect::<std::collections::HashSet<_>>().len()
        );
        assert_eq!(
            command(Path::new("C:\\Program Files\\Maple\\Maple.exe")),
            "\"C:\\Program Files\\Maple\\Maple.exe\" \"%1\""
        );
        assert!(!PROG_ID.contains(' '));
    }

    #[test]
    fn the_store_package_declares_the_same_types() {
        let manifest = include_str!("../packaging/msix/AppxManifest.xml");
        let declared: Vec<String> = manifest
            .split("<uap:FileType>")
            .skip(1)
            .filter_map(|rest| rest.split_once("</uap:FileType>"))
            .map(|(extension, _)| extension.to_owned())
            .collect();
        assert_eq!(declared, extensions());
    }

    #[test]
    fn a_drop_opens_a_folder_before_a_photo_and_skips_other_files() {
        let folder = tempfile::tempdir().unwrap();
        let photo = folder.path().join("a.jpg");
        let notes = folder.path().join("notes.txt");
        std::fs::write(&photo, b"x").unwrap();
        std::fs::write(&notes, b"x").unwrap();
        assert_eq!(
            dropped(&[notes.clone(), photo.clone()]),
            Some(photo.as_path())
        );
        assert_eq!(
            dropped(&[photo.clone(), folder.path().to_path_buf()]),
            Some(folder.path())
        );
        assert_eq!(dropped(&[notes]), None);
    }
}
