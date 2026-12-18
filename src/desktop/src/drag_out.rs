//! Dragging photos out of the grid into a file manager or another app. Each photo takes
//! its sidecar along, so the edits arrive with it. GPUI hands the drag to the system on
//! macOS and Wayland once the pointer leaves the window; on Windows the shell's own drag
//! loop does it here. X11 has no outbound drag.
use std::path::PathBuf;

use gpui::{ExternalDragPayload, FileDragPaths};

use crate::{app::Browser, photo_moving::DraggedPhoto};

/// Each photo followed by its sidecar, when it has one.
fn with_sidecars(photos: Vec<PathBuf>) -> Vec<PathBuf> {
    photos
        .into_iter()
        .flat_map(|photo| {
            let sidecar = maple_sidecar::sidecar_path(&photo)
                .ok()
                .filter(|sidecar| sidecar.is_file());
            std::iter::once(photo).chain(sidecar)
        })
        .collect()
}

impl Browser {
    /// The files a drag carries: the whole selection when the photo is part of one.
    pub(crate) fn dragged_files(&self, dragged: &DraggedPhoto) -> Vec<PathBuf> {
        let photos = self
            .context_targets(dragged.photo())
            .into_iter()
            .map(|(photo, _)| photo)
            .collect();
        with_sidecars(photos)
    }

    pub(crate) fn drag_payload(&self, dragged: &DraggedPhoto) -> Option<ExternalDragPayload> {
        let files = self.dragged_files(dragged);
        (!files.is_empty()).then(|| {
            ExternalDragPayload::Files(FileDragPaths::new(
                files.into_iter().map(|file| (file, false)),
            ))
        })
    }

    #[cfg(not(windows))]
    pub(crate) fn drag_out(&self, root: gpui::Div, _: &mut gpui::Context<Self>) -> gpui::Div {
        root
    }

    /// Once the pointer leaves the window the in-app drag ends and the shell's begins.
    #[cfg(windows)]
    pub(crate) fn drag_out(&self, root: gpui::Div, cx: &mut gpui::Context<Self>) -> gpui::Div {
        use gpui::{prelude::*, Bounds, DragMoveEvent, Point};
        root.on_drag_move(
            cx.listener(|this, moved: &DragMoveEvent<DraggedPhoto>, window, cx| {
                let inside = Bounds::new(Point::default(), window.viewport_size())
                    .contains(&moved.event.position);
                if inside {
                    return;
                }
                let files = this.dragged_files(moved.drag(cx));
                cx.stop_active_drag(window);
                // The shell's drag loop pumps messages, so it must not run inside this event.
                cx.spawn(async move |_, _| {
                    if let Err(error) = shell::drag(&files) {
                        crate::diag::log(format!("drag out: {error}"));
                    }
                })
                .detach();
                cx.notify();
            }),
        )
    }
}

#[cfg(windows)]
mod shell {
    use std::{os::windows::ffi::OsStrExt, path::PathBuf, ptr::null_mut};

    use windows_shell::{
        core::{Result, PCWSTR},
        Win32::{
            System::{
                Com::{IBindCtx, IDataObject},
                Ole::{IDropSource, DROPEFFECT_COPY},
            },
            UI::Shell::{
                BHID_DataObject, Common::ITEMIDLIST, ILFree, SHCreateShellItemArrayFromIDLists,
                SHDoDragDrop, SHParseDisplayName,
            },
        },
    };

    /// Offers `files` as a copy and returns when they are dropped or the drag is given up.
    pub(super) fn drag(files: &[PathBuf]) -> Result<()> {
        let lists: Vec<*mut ITEMIDLIST> = files
            .iter()
            .filter_map(|file| {
                let wide: Vec<u16> = file.as_os_str().encode_wide().chain(Some(0)).collect();
                let mut list = null_mut();
                // SAFETY: `wide` is NUL-terminated and outlives the call; `list` receives an
                // allocation that is freed below.
                unsafe {
                    SHParseDisplayName(PCWSTR(wide.as_ptr()), None::<&IBindCtx>, &mut list, 0, None)
                }
                .ok()
                .map(|()| list)
            })
            .collect();
        let borrowed: Vec<*const ITEMIDLIST> = lists.iter().map(|list| list.cast_const()).collect();
        // SAFETY: every pointer in `borrowed` is a live item list from SHParseDisplayName, and
        // the data object holds its own references for as long as the drag runs.
        let dropped = unsafe {
            SHCreateShellItemArrayFromIDLists(&borrowed)
                .and_then(|items| {
                    items.BindToHandler::<_, IDataObject>(None::<&IBindCtx>, &BHID_DataObject)
                })
                .and_then(|data| SHDoDragDrop(None, &data, None::<&IDropSource>, DROPEFFECT_COPY))
        };
        for list in lists {
            // SAFETY: each list came from SHParseDisplayName and is freed exactly once.
            unsafe { ILFree(Some(list.cast_const())) };
        }
        dropped.map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::with_sidecars;

    #[test]
    fn a_photo_takes_its_sidecar_along_when_it_has_one() {
        let folder = tempfile::tempdir().unwrap();
        let [edited, plain] = ["a.dng", "b.dng"].map(|name| folder.path().join(name));
        let sidecar = maple_sidecar::sidecar_path(&edited).unwrap();
        for file in [&edited, &plain, &sidecar] {
            std::fs::write(file, b"x").unwrap();
        }
        assert_eq!(
            with_sidecars(vec![edited.clone(), plain.clone()]),
            [edited, sidecar, plain]
        );
    }
}
