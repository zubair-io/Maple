//! Renaming a saved preset, and carrying presets between computers as files.
use std::path::PathBuf;

use gpui::{
    accesskit::Role, div, prelude::*, px, AnyElement, Context, PathPromptOptions, SharedString,
    Window,
};

use super::NO_STORE;
use crate::{
    app::Browser,
    icons::icon,
    presets::{self, Preset},
    theme,
};

impl Browser {
    pub(super) fn begin_rename(
        &mut self,
        preset: &Preset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (field, typed) = self.name_field(preset.name.clone(), window, cx);
        if let Some(sheet) = self.grid_menu.presets.as_mut() {
            sheet.field = field;
            sheet._typed = typed;
            sheet.renaming = Some(preset.id.clone());
            sheet.error = None;
            sheet.note = None;
        }
        cx.notify();
    }

    pub(super) fn after_presets(
        &mut self,
        outcome: Result<String, String>,
        cx: &mut Context<Self>,
    ) {
        let Some(sheet) = self.grid_menu.presets.as_mut() else {
            return;
        };
        if let Some(folder) = presets::folder() {
            sheet.saved = presets::saved(&folder);
        }
        let said = outcome.clone().unwrap_or_else(|refused| refused);
        match outcome {
            Ok(note) => {
                sheet.note = Some(note.into());
                sheet.error = None;
            }
            Err(refused) => {
                sheet.note = None;
                sheet.error = Some(refused.into());
            }
        }
        self.announce(said);
        cx.notify();
    }

    pub(super) fn import_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
            let _ = this.update(cx, |this, cx| {
                let outcome = presets::folder()
                    .ok_or_else(|| NO_STORE.to_owned())
                    .and_then(|folder| {
                        presets::imported(&folder, &file).map_err(|refusal| refusal.to_string())
                    })
                    .map(|preset| format!("Imported {}.", preset.name));
                this.after_presets(outcome, cx);
            });
        })
        .detach();
    }

    fn export_preset(&mut self, preset: Preset, window: &mut Window, cx: &mut Context<Self>) {
        let start = self
            .folder
            .clone()
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_default();
        let suggested = format!("{}.json", preset.name);
        let chosen = cx.prompt_for_new_path(&start, Some(&suggested));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(file))) = chosen.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                let outcome = presets::exported(&preset, &file)
                    .map(|()| format!("Exported {} to {}.", preset.name, file.display()))
                    .map_err(|refusal| refusal.to_string());
                this.after_presets(outcome, cx);
            });
        })
        .detach();
    }

    fn row_button(
        &self,
        verb: &'static str,
        glyph: &'static str,
        preset: &Preset,
    ) -> gpui::Stateful<gpui::Div> {
        let hover = theme::ui_token("surface_hover");
        div()
            .id(SharedString::from(format!("preset-{verb}-{}", preset.id)))
            .role(Role::Button)
            .aria_label(SharedString::from(format!("{verb} {}", preset.name)))
            .size(px(28.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(theme::radius("control")))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(icon(glyph, 16.0, self.theme.ink_muted))
    }

    pub(super) fn saved_row_actions(
        &self,
        preset: &Preset,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let renamed = preset.clone();
        let exported = preset.clone();
        let id = preset.id.clone();
        vec![
            self.row_button("Rename", "edit", preset)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.begin_rename(&renamed, window, cx);
                }))
                .into_any_element(),
            self.row_button("Export", "ios_share", preset)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.export_preset(exported.clone(), window, cx);
                }))
                .into_any_element(),
            self.row_button("Delete", "delete", preset)
                .on_click(cx.listener(move |this, _, _, cx| this.delete_preset(&id, cx)))
                .into_any_element(),
        ]
    }
}
