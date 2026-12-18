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
    icons::icon,
    overlays::{self, Dialog},
    presets::{self, Preset},
    text_field::{Submit, TextField},
    theme,
};

const LIST_MAX_HEIGHT: f32 = 320.0;

pub(crate) struct Presets {
    saved: Vec<Preset>,
    field: Entity<TextField>,
    error: Option<SharedString>,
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
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<TextField>, Subscription) {
        let field = cx.new(|cx| TextField::new("Preset name", String::new(), &self.theme, cx));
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
        let (field, typed) = self.name_field(window, cx);
        self.grid_menu.presets = Some(Presets {
            saved: presets::folder()
                .map(|folder| presets::saved(&folder))
                .unwrap_or_default(),
            field,
            error: None,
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
        let saved = presets::folder()
            .ok_or_else(|| "There is no folder to keep presets in.".to_owned())
            .and_then(|folder| {
                presets::save(&folder, &name, self.captured_settings())
                    .map(|_| presets::saved(&folder))
                    .map_err(|refusal| refusal.to_string())
            });
        let fresh = saved.is_ok().then(|| self.name_field(window, cx));
        let Some(sheet) = self.grid_menu.presets.as_mut() else {
            return;
        };
        match saved {
            Ok(list) => {
                sheet.saved = list;
                sheet.error = None;
            }
            Err(refused) => sheet.error = Some(refused.into()),
        }
        if let Some((field, typed)) = fresh {
            sheet.field = field;
            sheet._typed = typed;
        }
        cx.notify();
    }

    fn delete_preset(&mut self, id: &str, cx: &mut Context<Self>) {
        let deleted = presets::folder()
            .ok_or_else(|| "There is no folder to keep presets in.".to_owned())
            .and_then(|folder| presets::delete(&folder, id));
        if let Some(sheet) = self.grid_menu.presets.as_mut() {
            match deleted {
                Ok(()) => {
                    sheet.saved.retain(|preset| preset.id != id);
                    sheet.error = None;
                }
                Err(failed) => sheet.error = Some(failed.into()),
            }
        }
        cx.notify();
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
        let delete = (!preset.built_in).then(|| {
            let id = preset.id.clone();
            div()
                .id(SharedString::from(format!("preset-delete-{}", preset.id)))
                .role(Role::Button)
                .aria_label(SharedString::from(format!("Delete {}", preset.name)))
                .size(px(28.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(theme::radius("control")))
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .on_click(cx.listener(move |this, _, _, cx| this.delete_preset(&id, cx)))
                .child(icon("delete", 16.0, theme.ink_muted))
        });
        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .text_size(px(14.0))
            .child(apply)
            .children(delete)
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
        let hint = match count {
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
            .when(!sheet.saved.is_empty(), |list| {
                list.child(heading("Saved"))
                    .children(sheet.saved.iter().map(|preset| self.preset_row(preset, cx)))
            });
        let form = div()
            .flex()
            .flex_col()
            .gap(px(theme::space(2)))
            .on_action(cx.listener(|this, _: &Submit, window, cx| this.save_preset(window, cx)))
            .child(list)
            .child(heading("Save current settings"))
            .child(sheet.field.clone())
            .child(div().text_size(px(12.0)).text_color(muted).child(hint))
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
            action: "Save Preset".into(),
            destructive: false,
            enabled: named && count > 0,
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
