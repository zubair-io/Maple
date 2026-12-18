//! Importing an Adobe lens profile for the open photo, as the WinUI app did: the file is
//! resolved against the photo before it is offered, a profile that only approximates the
//! shot needs a yes first, and one made for another camera or lens is refused with the
//! resolver's reason.
use std::sync::Arc;

use gpui::{div, prelude::*, px, AnyElement, Context, PathPromptOptions, SharedString, Window};
use raw_core::RawImage;

use crate::{
    app::Browser,
    lens_store::{self, Imported},
    overlays::{self, Dialog},
};

pub(in crate::editor) enum Import {
    Refused(SharedString),
    Approximate(Imported),
}

fn imported(file: &std::path::Path, raw: &RawImage) -> Result<Imported, String> {
    let imported = lens_store::import(file, raw)?;
    let folder = lens_store::folder().ok_or("There is no folder to keep lens profiles in.")?;
    imported.keep(&folder)?;
    Ok(imported)
}

impl Browser {
    fn open_raw(&self) -> Option<Arc<RawImage>> {
        self.editor.as_ref()?.session()?.source.raw.clone()
    }

    pub(super) fn import_lens_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(raw) = self.open_raw() else {
            return;
        };
        if let Some(editor) = self.editor.as_mut() {
            editor.picker.lens_import = None;
        }
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            let Some(file) = paths.into_iter().next() else {
                return;
            };
            let photo = Arc::clone(&raw);
            let read = cx
                .background_executor()
                .spawn(async move { imported(&file, &photo) })
                .await;
            let _ = this.update(cx, |this, cx| this.lens_imported(&raw, read, cx));
        })
        .detach();
    }

    /// The answer is dropped when the editor has moved to another photo meanwhile.
    fn lens_imported(
        &mut self,
        raw: &Arc<RawImage>,
        read: Result<Imported, String>,
        cx: &mut Context<Self>,
    ) {
        if !self.open_raw().is_some_and(|open| Arc::ptr_eq(&open, raw)) {
            return;
        }
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        editor.picker.lens_import = match read {
            Err(reason) => Some(Import::Refused(reason.into())),
            Ok(imported) if imported.approximations.is_empty() => {
                editor.set_lens_profile(imported.reference);
                None
            }
            Ok(imported) => Some(Import::Approximate(imported)),
        };
        cx.notify();
    }

    pub(crate) fn stop_lens_import(&mut self, cx: &mut Context<Self>) -> bool {
        let asked = self
            .editor
            .as_mut()
            .and_then(|editor| editor.picker.lens_import.take());
        if asked.is_some() {
            cx.notify();
        }
        matches!(asked, Some(Import::Approximate(_)))
    }

    pub(super) fn lens_import_note(&self) -> Option<AnyElement> {
        match self.editor.as_ref()?.picker.lens_import.as_ref()? {
            Import::Refused(reason) => Some(
                div()
                    .id("editor-lens-import-refused")
                    .text_size(px(11.0))
                    .text_color(self.theme.error_text)
                    .child(reason.clone())
                    .into_any_element(),
            ),
            Import::Approximate(_) => None,
        }
    }

    pub(super) fn lens_import_dialog(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let Import::Approximate(imported) = self.editor.as_ref()?.picker.lens_import.as_ref()?
        else {
            return None;
        };
        let asked = Dialog {
            title: "Use This Lens Profile?".into(),
            message: format!(
                "The profile only approximates this photo. {}.",
                imported.approximations.join(". ")
            )
            .into(),
            field: None,
            action: "Use Anyway".into(),
            destructive: false,
            enabled: true,
        };
        let reference = imported.acknowledged();
        let browser = cx.entity().downgrade();
        let cancelling = browser.clone();
        let cancel = move |_: &mut Window, cx: &mut gpui::App| {
            let _ = cancelling.update(cx, |this, cx| {
                this.stop_lens_import(cx);
            });
        };
        Some(
            overlays::dialog(asked, &self.theme, window, cancel, move |_, cx| {
                let _ = browser.update(cx, |this, cx| {
                    if let Some(editor) = this.editor.as_mut() {
                        editor.picker.lens_import = None;
                        editor.set_lens_profile(reference.clone());
                    }
                    cx.notify();
                });
            })
            .into_any_element(),
        )
    }
}
