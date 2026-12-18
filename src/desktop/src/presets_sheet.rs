//! The editor's Presets sheet, as the Mac's `EditorPresets`: the built-in and saved
//! presets, each applied with one click as one undo step, and a name field that saves
//! the settings changed on the open photo.
use gpui::{
    accesskit::Role, div, prelude::*, px, AnyElement, Context, Entity, SharedString, Subscription,
    Window,
};

use crate::{
    app::{Browser, Mode},
    editor::Editor,
    overlays::{self, Dialog},
    presets::{self, Preset},
    text_field::{Submit, TextField},
    theme,
};

mod manage;

const LIST_MAX_HEIGHT: f32 = 320.0;
const NO_STORE: &str = "There is no folder to keep presets in.";

pub(crate) struct Presets {
    saved: Vec<Preset>,
    field: Entity<TextField>,
    error: Option<SharedString>,
    note: Option<SharedString>,
    renaming: Option<String>,
    _typed: Subscription,
}

fn summary(preset: &Preset) -> String {
    match preset.fields.len() {
        1 => "1 setting".to_owned(),
        many => format!("{many} settings"),
    }
}

impl Editor {
    /// Merges the preset into the open photo's settings as one undo step. False when it
    /// names nothing this app can apply.
    fn apply_preset(&mut self, preset: &Preset) -> bool {
        let merged = self.session().and_then(|session| {
            presets::applied(&session.document.model, &preset.fields, |control| {
                self.enabled(control)
            })
        });
        match merged {
            Some(model) => {
                self.replace_model(model);
                true
            }
            None => false,
        }
    }
}

impl Browser {
    fn name_field(
        &self,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<TextField>, Subscription) {
        let field = cx.new(|cx| TextField::new("Preset name", text, &self.theme, cx));
        field.update(cx, |field, cx| field.focus(window, cx));
        let typed = cx.observe(&field, |_, _, cx| cx.notify());
        (field, typed)
    }

    pub(crate) fn show_presets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ready = self
            .editor
            .as_ref()
            .is_some_and(|editor| editor.session().is_some());
        if self.mode != Mode::Edit || !ready || self.grid_menu.asking() {
            return;
        }
        let (field, typed) = self.name_field(String::new(), window, cx);
        self.grid_menu.presets = Some(Presets {
            saved: presets::folder()
                .map(|folder| presets::saved(&folder))
                .unwrap_or_default(),
            field,
            error: None,
            note: None,
            renaming: None,
            _typed: typed,
        });
        cx.notify();
    }

    pub(crate) fn stop_presets(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let stopped = self.grid_menu.presets.take().is_some();
        if stopped {
            window.focus(&self.focus, cx);
            cx.notify();
        }
        stopped
    }

    fn apply_preset(&mut self, preset: &Preset, window: &mut Window, cx: &mut Context<Self>) {
        let applied = self
            .editor
            .as_mut()
            .is_some_and(|editor| editor.apply_preset(preset));
        if applied {
            self.announce(format!("Applied {}", preset.name));
            self.stop_presets(window, cx);
        } else if let Some(sheet) = self.grid_menu.presets.as_mut() {
            sheet.error = Some(
                format!(
                    "\u{201c}{}\u{201d} has no settings this version can apply.",
                    preset.name
                )
                .into(),
            );
        }
        cx.notify();
    }

    fn captured_settings(&self) -> std::collections::BTreeMap<String, serde_json::Value> {
        self.editor
            .as_ref()
            .and_then(Editor::session)
            .map(|session| presets::captured(&session.document.model))
            .unwrap_or_default()
    }

    fn save_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sheet) = self.grid_menu.presets.as_ref() else {
            return;
        };
        let name = sheet.field.read(cx).text().to_owned();
        let renaming = sheet.renaming.clone();
        let outcome = presets::folder()
            .ok_or_else(|| NO_STORE.to_owned())
            .and_then(|folder| {
                match &renaming {
                    Some(id) => presets::rename(&folder, id, &name)
                        .map(|preset| format!("Renamed to {}.", preset.name)),
                    None => presets::save(&folder, &name, self.captured_settings())
                        .map(|preset| format!("Saved {}.", preset.name)),
                }
                .map_err(|refusal| refusal.to_string())
            });
        if outcome.is_ok() {
            let (field, typed) = self.name_field(String::new(), window, cx);
            if let Some(sheet) = self.grid_menu.presets.as_mut() {
                sheet.field = field;
                sheet._typed = typed;
                sheet.renaming = None;
            }
        }
        self.after_presets(outcome, cx);
    }

    fn delete_preset(&mut self, id: &str, cx: &mut Context<Self>) {
        let deleted = presets::folder()
            .ok_or_else(|| NO_STORE.to_owned())
            .and_then(|folder| presets::delete(&folder, id))
            .map(|()| "Preset deleted.".to_owned());
        if let Some(sheet) = self.grid_menu.presets.as_mut() {
            if sheet.renaming.as_deref() == Some(id) {
                sheet.renaming = None;
            }
        }
        self.after_presets(deleted, cx);
    }

    fn preset_row(&self, preset: &Preset, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let hover = theme::ui_token("surface_hover");
        let chosen = preset.clone();
        let apply = div()
            .id(SharedString::from(format!("preset-{}", preset.id)))
            .role(Role::Button)
            .aria_label(SharedString::from(format!("Apply {}", preset.name)))
            .flex_1()
            .min_w_0()
            .px(px(theme::space(2)))
            .py(px(theme::space(1)))
            .rounded(px(theme::radius("control")))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(theme::space(2)))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.apply_preset(&chosen, window, cx);
            }))
            .child(div().truncate().child(preset.name.clone()))
            .child(
                div()
                    .flex_none()
                    .text_size(px(12.0))
                    .text_color(theme.ink_muted)
                    .child(summary(preset)),
            );
        let actions = if preset.built_in {
            Vec::new()
        } else {
            self.saved_row_actions(preset, cx)
        };
        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .text_size(px(14.0))
            .child(apply)
            .children(actions)
            .into_any_element()
    }

    pub(crate) fn presets_sheet(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let sheet = self.grid_menu.presets.as_ref()?;
        let theme = &self.theme;
        let muted = theme.ink_muted;
        let heading = |text: &'static str| {
            div()
                .text_size(px(11.0))
                .text_color(muted)
                .child(crate::chrome::eyebrow(text))
        };
        let count = self.captured_settings().len();
        let renaming = sheet.renaming.is_some();
        let hint = match count {
            _ if renaming => "Enter renames the preset.".to_owned(),
            0 => "No edited settings to save \u{2014} adjust something first.".to_owned(),
            1 => "Saves 1 edited setting.".to_owned(),
            many => format!("Saves {many} edited settings."),
        };
        let built_in = presets::built_ins();
        let list = div()
            .id("presets-list")
            .max_h(px(LIST_MAX_HEIGHT))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(heading("Built-in"))
            .children(built_in.iter().map(|preset| self.preset_row(preset, cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(heading("Saved"))
                    .child(
                        crate::chrome::pill("Import\u{2026}", false, theme).on_click(
                            cx.listener(|this, _, window, cx| this.import_preset(window, cx)),
                        ),
                    ),
            )
            .children(sheet.saved.iter().map(|preset| self.preset_row(preset, cx)));
        let form = div()
            .flex()
            .flex_col()
            .gap(px(theme::space(2)))
            .on_action(cx.listener(|this, _: &Submit, window, cx| this.save_preset(window, cx)))
            .child(list)
            .child(heading(if renaming {
                "Rename preset"
            } else {
                "Save current settings"
            }))
            .child(sheet.field.clone())
            .child(div().text_size(px(12.0)).text_color(muted).child(hint))
            .children(
                sheet
                    .note
                    .clone()
                    .map(|note| div().text_size(px(12.0)).text_color(muted).child(note)),
            )
            .children(sheet.error.clone().map(|error| {
                div()
                    .text_size(px(12.0))
                    .text_color(theme.error_text)
                    .child(error)
            }))
            .into_any_element();
        let named = presets::normalized_name(sheet.field.read(cx).text()).is_some();
        let asked = Dialog {
            title: "Presets".into(),
            message: SharedString::default(),
            field: Some(form),
            action: if renaming { "Rename" } else { "Save Preset" }.into(),
            destructive: false,
            enabled: named && (renaming || count > 0),
        };
        let browser = cx.entity().downgrade();
        let cancel = {
            let browser = browser.clone();
            move |window: &mut Window, cx: &mut gpui::App| {
                let _ = browser.update(cx, |this, cx| {
                    this.stop_presets(window, cx);
                });
            }
        };
        Some(
            overlays::dialog(asked, theme, window, cancel, move |window, cx| {
                let _ = browser.update(cx, |this, cx| this.save_preset(window, cx));
            })
            .into_any_element(),
        )
    }
}
