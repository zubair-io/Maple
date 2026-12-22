//! What the shell takes from outside itself, as the WinUI app did (#2797): Explorer's
//! "Open with" list on Windows, the desktop entry's file associations on Linux, Finder's
//! Open With and the Dock icon on macOS, and folders or photos dropped on the window.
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

/// On Linux the desktop entry and Maple's MIME package carry the associations: each type the
/// shell opens, its MIME type, and the comment Maple declares for types shared-mime-info lacks.
#[cfg(test)]
const LINUX_TYPES: &[(&str, &str, Option<&str>)] = &[
    ("ari", "image/x-arri-ari", Some("ARRI raw image")),
    ("arw", "image/x-sony-arw", None),
    ("cr2", "image/x-canon-cr2", None),
    ("cr3", "image/x-canon-cr3", None),
    (
        "crm",
        "image/x-canon-crm",
        Some("Canon Cinema RAW Light image"),
    ),
    ("crw", "image/x-canon-crw", None),
    ("dcr", "image/x-kodak-dcr", None),
    ("dcs", "image/x-kodak-dcs", Some("Kodak DCS raw image")),
    ("dng", "image/x-adobe-dng", None),
    ("erf", "image/x-epson-erf", Some("Epson ERF raw image")),
    (
        "iiq",
        "image/x-phaseone-iiq",
        Some("Phase One IIQ raw image"),
    ),
    ("kdc", "image/x-kodak-kdc", None),
    ("mef", "image/x-mamiya-mef", Some("Mamiya MEF raw image")),
    ("mos", "image/x-leaf-mos", Some("Leaf MOS raw image")),
    ("mrw", "image/x-minolta-mrw", None),
    ("nef", "image/x-nikon-nef", None),
    ("nrw", "image/x-nikon-nrw", None),
    ("orf", "image/x-olympus-orf", None),
    ("ori", "image/x-olympus-ori", Some("Olympus ORI raw image")),
    ("pef", "image/x-pentax-pef", None),
    ("raf", "image/x-fuji-raf", None),
    ("raw", "image/x-panasonic-rw", None),
    ("rw2", "image/x-panasonic-rw2", None),
    ("rwl", "image/x-leica-rwl", Some("Leica RWL raw image")),
    ("srw", "image/x-samsung-srw", Some("Samsung SRW raw image")),
    (
        "3fr",
        "image/x-hasselblad-3fr",
        Some("Hasselblad 3FR raw image"),
    ),
    (
        "fff",
        "image/x-hasselblad-fff",
        Some("Hasselblad FFF raw image"),
    ),
    ("x3f", "image/x-sigma-x3f", None),
    (
        "qtk",
        "image/x-apple-quicktake",
        Some("Apple QuickTake raw image"),
    ),
    ("jpg", "image/jpeg", None),
    ("jpeg", "image/jpeg", None),
    ("png", "image/png", None),
    ("webp", "image/webp", None),
    ("tif", "image/tiff", None),
    ("tiff", "image/tiff", None),
];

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

/// The local paths among the `file://` URLs macOS hands over when Finder opens files or
/// folders with the app, or they are dropped on its Dock icon.
pub fn finder_paths(urls: &[String]) -> Vec<std::path::PathBuf> {
    urls.iter()
        .filter_map(|url| url::Url::parse(url).ok())
        .filter(|url| url.scheme() == "file")
        .filter_map(|url| url.to_file_path().ok())
        .collect()
}

impl Browser {
    /// A folder joins the sidebar and opens; a photo opens in its folder, as
    /// `maple-desktop <photo>` does. Used for drops on the window and Finder's Open With.
    pub fn open_external(
        &mut self,
        paths: &[std::path::PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.grid_menu.asking() {
            return;
        }
        match dropped(paths) {
            Some(folder) if folder.is_dir() => self.pick(folder, window, cx),
            Some(photo) => self.open_photo(photo, window, cx),
            None => {}
        }
    }

    pub(crate) fn drop_target(&self, root: gpui::Div, cx: &mut Context<Self>) -> gpui::Div {
        root.on_drop(
            cx.listener(|this, paths: &ExternalPaths, window: &mut Window, cx| {
                this.open_external(paths.paths(), window, cx);
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finder_urls_become_local_paths_and_other_schemes_are_ignored() {
        let urls = [
            "file:///Users/me/Shoot%20One/IMG_0001.CR3".to_owned(),
            "file:///Users/me/Caf%C3%A9/".to_owned(),
            "https://example.com/photo.dng".to_owned(),
            "not a url".to_owned(),
        ];
        #[cfg(unix)]
        assert_eq!(
            finder_paths(&urls),
            [
                std::path::PathBuf::from("/Users/me/Shoot One/IMG_0001.CR3"),
                std::path::PathBuf::from("/Users/me/Café/"),
            ]
        );
        #[cfg(windows)]
        assert_eq!(finder_paths(&urls).len(), 0);
    }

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
    fn the_linux_table_covers_every_type_the_shell_opens() {
        let mut listed: Vec<String> = LINUX_TYPES
            .iter()
            .map(|(extension, _, _)| format!(".{extension}"))
            .collect();
        listed.sort();
        assert_eq!(listed, extensions());
    }

    #[test]
    fn the_linux_desktop_entry_associates_exactly_those_types() {
        let entry = include_str!("../packaging/linux/app.justmaple.aperture.desktop");
        let mut seen = std::collections::HashSet::new();
        let expected: Vec<&str> = LINUX_TYPES
            .iter()
            .map(|(_, mime, _)| *mime)
            .filter(|mime| seen.insert(*mime))
            .collect();
        let declared = entry
            .lines()
            .find_map(|line| line.strip_prefix("MimeType="))
            .expect("the desktop entry declares MimeType");
        assert_eq!(declared, format!("{};", expected.join(";")));
        assert!(entry.lines().any(|line| line == "Exec=maple %f"));
    }

    #[test]
    fn maples_mime_package_declares_exactly_the_types_shared_mime_info_lacks() {
        let package = include_str!("../packaging/linux/app.justmaple.aperture.xml");
        let attribute = |text: &str, name: &str| {
            let (_, rest) = text.split_once(&format!("{name}=\"")).expect(name);
            rest.split_once('"').expect(name).0.to_owned()
        };
        let declared: std::collections::BTreeSet<(String, String, String)> = package
            .split("<mime-type ")
            .skip(1)
            .map(|block| {
                let block = block.split_once("</mime-type>").expect("closed").0;
                assert_eq!(attribute(block, "sub-class-of type"), "image/x-dcraw");
                let comment = block
                    .split_once("<comment>")
                    .and_then(|(_, rest)| rest.split_once("</comment>"))
                    .expect("comment")
                    .0;
                (
                    attribute(block, "type"),
                    attribute(block, "glob pattern"),
                    comment.to_owned(),
                )
            })
            .collect();
        let expected = LINUX_TYPES
            .iter()
            .filter_map(|(extension, mime, comment)| {
                Some((
                    (*mime).to_owned(),
                    format!("*.{extension}"),
                    (*comment)?.to_owned(),
                ))
            })
            .collect();
        assert_eq!(declared, expected);
    }

    /// The installed database is the ground truth for the types Maple does not declare;
    /// skip-passes where shared-mime-info is absent (macOS, Windows).
    #[test]
    fn the_system_mime_database_knows_every_type_maple_relies_on() {
        let Ok(globs) = std::fs::read_to_string("/usr/share/mime/globs2") else {
            return;
        };
        let entries: std::collections::BTreeSet<(&str, &str)> = globs
            .lines()
            .filter_map(|line| {
                let mut fields = line.split(':');
                let _weight = fields.next()?;
                Some((fields.next()?, fields.next()?))
            })
            .collect();
        let missing: Vec<String> = LINUX_TYPES
            .iter()
            .filter(|(_, _, comment)| comment.is_none())
            .map(|(extension, mime, _)| (*mime, format!("*.{extension}")))
            .filter(|(mime, glob)| !entries.contains(&(*mime, glob.as_str())))
            .map(|(mime, glob)| format!("{mime} {glob}"))
            .collect();
        assert!(missing.is_empty(), "not in shared-mime-info: {missing:?}");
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
