//! Asking for a folder's name, as the Mac's New Folder and Rename Folder alerts do, then
//! making or renaming the folder the way its `LocalFileOperations+Folders` does: the
//! name is checked first, and nothing already on disk is ever replaced.
use std::{
    fs, io,
    path::{Path, PathBuf},
};

use gpui::{div, prelude::*, AnyElement, Context, Entity, Subscription, Window};
use raw_core::filename::validate_filename;

use crate::{
    app::Browser,
    diag,
    folder_menu::name_of,
    folders,
    overlays::{self, Dialog},
    text_field::{Submit, TextField},
};

pub(crate) const INVALID_NAME: &str =
    "Names can't contain \"/\", start or end with a dot or space, \
     or be a reserved device name (like CON or COM1).";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    New,
    Rename,
}

pub(crate) struct Naming {
    kind: Kind,
    /// The folder to make the new one in, or the folder to rename.
    folder: PathBuf,
    field: Entity<TextField>,
    _typed: Subscription,
}

fn accepted(draft: &str) -> Option<&str> {
    let name = draft.trim();
    validate_filename(name).is_ok().then_some(name)
}

fn invalid(name: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("\u{201c}{name}\u{201d} is not a valid name"),
    )
}

fn create(parent: &Path, name: &str) -> io::Result<PathBuf> {
    validate_filename(name).map_err(|_| invalid(name))?;
    let made = parent.join(name);
    fs::create_dir(&made)?;
    Ok(made)
}

/// A rename that only changes the case lands on the folder itself where names ignore
/// case, so the place is taken only when what is there is a different folder.
pub(crate) fn rename(folder: &Path, name: &str) -> io::Result<PathBuf> {
    validate_filename(name).map_err(|_| invalid(name))?;
    let renamed = folder.with_file_name(name);
    if renamed == folder {
        return Ok(renamed);
    }
    let taken = match fs::canonicalize(&renamed) {
        Ok(there) => fs::canonicalize(folder).map_or(true, |own| own != there),
        Err(_) => renamed.symlink_metadata().is_ok(),
    };
    if taken {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("\u{201c}{name}\u{201d} already exists"),
        ));
    }
    fs::rename(folder, &renamed)?;
    Ok(renamed)
}

impl Browser {
    pub(crate) fn ask_for_name(
        &mut self,
        kind: Kind,
        folder: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let draft = match kind {
            Kind::New => String::new(),
            Kind::Rename => name_of(folder),
        };
        let field = cx.new(|cx| TextField::new("Name", draft, &self.theme, cx));
        field.update(cx, |field, cx| field.focus(window, cx));
        self.grid_menu.folders.naming = Some(Naming {
            kind,
            folder: folder.to_path_buf(),
            _typed: cx.observe(&field, |_, _, cx| cx.notify()),
            field,
        });
        cx.notify();
    }

    /// Takes the question down and gives the keys back to the window.
    pub(crate) fn stop_naming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.grid_menu.folders.naming.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    fn commit_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(naming) = self.grid_menu.folders.naming.as_ref() else {
            return;
        };
        let Some(name) = accepted(naming.field.read(cx).text()).map(str::to_string) else {
            return;
        };
        let (kind, folder) = (naming.kind, naming.folder.clone());
        self.stop_naming(window, cx);
        let menu = &self.grid_menu;
        if menu.folders.busy() || menu.trashing.is_some() || menu.naming.busy() {
            return;
        }
        let saving = self
            .pending_writes
            .keys()
            .any(|sidecar| sidecar.starts_with(&folder));
        if kind == Kind::Rename && saving {
            self.error = Some("These photos are still saving. Try again in a moment.".into());
            return;
        }
        self.grid_menu.folders.renaming = Some(cx.spawn_in(window, async move |this, cx| {
            let done = cx
                .background_executor()
                .spawn({
                    let (folder, name) = (folder.clone(), name.clone());
                    async move {
                        match kind {
                            Kind::New => create(&folder, &name),
                            Kind::Rename => rename(&folder, &name),
                        }
                    }
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.grid_menu.folders.renaming = None;
                match (done, kind) {
                    (Ok(_), Kind::New) => this.folder_made(&folder, cx),
                    (Ok(renamed), Kind::Rename) => {
                        this.folder_renamed(&folder, &renamed, window, cx)
                    }
                    (Err(error), _) => {
                        diag::log(format!("name {}: {error}", folder.display()));
                        let tried = match kind {
                            Kind::New => format!("create \u{201c}{name}\u{201d}"),
                            Kind::Rename => {
                                format!("rename \u{201c}{}\u{201d}", name_of(&folder))
                            }
                        };
                        this.error = Some(format!("Couldn't {tried}: {error}").into());
                    }
                }
                cx.notify();
            });
        }));
    }

    fn folder_made(&mut self, parent: &Path, cx: &mut Context<Self>) {
        self.tree.expand(parent);
        self.list_folders(vec![parent.to_path_buf()], cx);
        if self.folder.as_deref() == Some(parent) {
            self.subfolders = folders::subfolders(parent);
        }
    }

    fn folder_renamed(
        &mut self,
        from: &Path,
        to: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tree.renamed(from, to) {
            self.save_roots();
        }
        let Some(open) = self.folder.clone() else {
            return;
        };
        if open.starts_with(from) {
            self.open(&folders::rebased(&open, from, to), window, cx);
        } else if from.parent() == Some(open.as_path()) {
            self.subfolders = folders::subfolders(&open);
        }
    }

    pub(crate) fn naming_dialog(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let naming = self.grid_menu.folders.naming.as_ref()?;
        let valid = accepted(naming.field.read(cx).text()).is_some();
        let (title, action, hint) = match naming.kind {
            Kind::New => (
                "New Folder",
                "Create",
                format!("Creates a new folder inside {}.", name_of(&naming.folder)),
            ),
            Kind::Rename => ("Rename Folder", "Rename", String::new()),
        };
        let browser = cx.entity().downgrade();
        let cancel = {
            let browser = browser.clone();
            move |window: &mut Window, cx: &mut gpui::App| {
                let _ = browser.update(cx, |this, cx| this.stop_naming(window, cx));
            }
        };
        let field = div()
            .on_action(cx.listener(|this, _: &Submit, window, cx| this.commit_name(window, cx)))
            .child(naming.field.clone())
            .into_any_element();
        let asked = Dialog {
            title: title.into(),
            message: if valid { hint } else { INVALID_NAME.into() }.into(),
            field: Some(field),
            action,
            destructive: false,
            enabled: valid,
        };
        Some(
            overlays::dialog(asked, &self.theme, window, cancel, move |window, cx| {
                let _ = browser.update(cx, |this, cx| this.commit_name(window, cx));
            })
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_trimmed_and_checked_before_it_is_accepted() {
        assert_eq!(accepted("  Maui 2025\n"), Some("Maui 2025"));
        assert_eq!(accepted("   "), None);
        assert_eq!(accepted("../escape"), None);
        assert_eq!(accepted(".hidden"), None);
        assert_eq!(accepted("CON"), None);
    }

    #[test]
    fn a_new_folder_never_lands_outside_its_parent_or_on_another() {
        let parent = tempfile::tempdir().unwrap();
        let made = create(parent.path(), "Selects").unwrap();
        assert!(made.is_dir());
        assert_eq!(
            create(parent.path(), "Selects").unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(
            create(parent.path(), "../escape").unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
    }

    #[test]
    fn a_rename_keeps_the_contents_and_refuses_a_taken_name() {
        let parent = tempfile::tempdir().unwrap();
        let shoot = create(parent.path(), "Shoot").unwrap();
        fs::write(shoot.join("photo.dng"), b"raw").unwrap();
        let taken = create(parent.path(), "Taken").unwrap();
        fs::write(taken.join("keep.dng"), b"keep").unwrap();
        assert_eq!(
            rename(&shoot, "Taken").unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert!(shoot.join("photo.dng").exists());
        let renamed = rename(&shoot, "Maui").unwrap();
        assert_eq!(fs::read(renamed.join("photo.dng")).unwrap(), b"raw");
        assert!(!shoot.exists());
        assert_eq!(rename(&renamed, "Maui").unwrap(), renamed);
        let recased = rename(&renamed, "MAUI").unwrap();
        assert_eq!(fs::read(recased.join("photo.dng")).unwrap(), b"raw");
        assert!(taken.join("keep.dng").exists());
    }
}
