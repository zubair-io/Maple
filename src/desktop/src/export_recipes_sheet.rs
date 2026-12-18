//! The Export sheet's recipes: the saved ones to pick from, a name that saves the
//! sheet's own choices, and a recipe file brought in or sent out.
use std::path::PathBuf;

use gpui::{
    accesskit::Role, div, prelude::*, px, AnyElement, Context, PathPromptOptions, SharedString,
    Window,
};
use raw_core::export_recipe::ExportRecipe;

use crate::{
    app::Browser, chrome::pill, export_recipes, export_sheet::Exporting, text_field::Submit, theme,
};

const NAME_WIDTH: f32 = 200.0;
const NAME_LIMIT: usize = 80;
const NO_STORE: &str = "There is no folder to keep recipes in.";

impl Browser {
    fn idle_export(&mut self) -> Option<&mut Exporting> {
        self.grid_menu.export.as_mut().filter(|it| !it.busy())
    }

    fn choose_recipe(&mut self, name: Option<&str>, cx: &mut Context<Self>) {
        if let Some(exporting) = self.idle_export() {
            exporting.recipe = name.and_then(|name| {
                let found = exporting.recipes.iter().find(|it| it.name == name);
                found.cloned()
            });
            exporting.note = None;
        }
        cx.notify();
    }

    /// Keeps what a store change left, and says so or says why not.
    fn after_recipes(
        &mut self,
        changed: Result<Vec<ExportRecipe>, String>,
        chosen: Option<ExportRecipe>,
        said: &str,
        cx: &mut Context<Self>,
    ) {
        if let Some(exporting) = self.grid_menu.export.as_mut() {
            match changed {
                Ok(recipes) => {
                    exporting.recipes = recipes;
                    exporting.recipe = chosen;
                    exporting.note = Some(said.to_owned().into());
                }
                Err(refused) => exporting.note = Some(refused.into()),
            }
        }
        cx.notify();
    }

    fn save_recipe(&mut self, cx: &mut Context<Self>) {
        let Some(exporting) = self.grid_menu.export.as_ref().filter(|it| !it.busy()) else {
            return;
        };
        let name = exporting.name.read(cx).text().trim().to_owned();
        let Some(choices) = exporting
            .choices(cx)
            .filter(|_| (1..=NAME_LIMIT).contains(&name.chars().count()))
        else {
            return;
        };
        let recipe = choices.recipe(&name);
        let saved = export_recipes::folder()
            .ok_or_else(|| NO_STORE.to_owned())
            .and_then(|folder| export_recipes::save(&folder, &recipe));
        self.after_recipes(saved, Some(recipe), "Recipe saved.", cx);
    }

    fn delete_recipe(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self
            .idle_export()
            .and_then(|it| Some(it.recipe.as_ref()?.name.clone()))
        else {
            return;
        };
        let left = export_recipes::folder()
            .ok_or_else(|| NO_STORE.to_owned())
            .and_then(|folder| export_recipes::remove(&folder, &name));
        self.after_recipes(left, None, "Recipe deleted.", cx);
    }

    fn import_recipe(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.idle_export().is_none() {
            return;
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
            let _ = this.update(cx, |this, cx| {
                let read = export_recipes::imported(&file);
                let kept = read.clone().and_then(|recipe| {
                    let folder = export_recipes::folder().ok_or_else(|| NO_STORE.to_owned())?;
                    export_recipes::save(&folder, &recipe)
                });
                this.after_recipes(kept, read.ok(), "Recipe imported.", cx);
            });
        })
        .detach();
    }

    fn export_recipe(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(recipe) = self.idle_export().and_then(|it| it.recipe.clone()) else {
            return;
        };
        let start = self
            .folder
            .clone()
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_default();
        let suggested = format!("{}.json", recipe.name);
        let chosen = cx.prompt_for_new_path(&start, Some(&suggested));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(file))) = chosen.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                let note = match export_recipes::exported(&recipe, &file) {
                    Ok(()) => format!("Recipe written to {}.", file.display()),
                    Err(refused) => refused,
                };
                if let Some(exporting) = this.grid_menu.export.as_mut() {
                    exporting.note = Some(note.into());
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn recipe_group(&self, exporting: &Exporting, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let chosen = exporting.recipe.as_ref().map(|recipe| recipe.name.as_str());
        let custom = pill("Custom", chosen.is_none(), theme)
            .on_click(cx.listener(|this, _, _, cx| this.choose_recipe(None, cx)));
        let saved = exporting.recipes.iter().map(|recipe| {
            let name = recipe.name.clone();
            pill(
                SharedString::from(recipe.name.clone()),
                chosen == Some(recipe.name.as_str()),
                theme,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.choose_recipe(Some(&name), cx)))
        });
        let import = pill("Import\u{2026}", false, theme)
            .on_click(cx.listener(|this, _, window, cx| this.import_recipe(window, cx)));
        let for_chosen = chosen.is_some().then(|| {
            [
                pill("Export Recipe\u{2026}", false, theme)
                    .on_click(cx.listener(|this, _, window, cx| this.export_recipe(window, cx))),
                pill("Delete Recipe", false, theme)
                    .on_click(cx.listener(|this, _, _, cx| this.delete_recipe(cx))),
            ]
        });
        div()
            .id("export-recipes")
            .role(Role::Group)
            .aria_label("Recipe")
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.ink_muted)
                    .child("Recipe"),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(theme::space(1)))
                    .child(custom)
                    .children(saved)
                    .child(import)
                    .children(for_chosen.into_iter().flatten()),
            )
            .children(exporting.note.clone().map(|note| {
                div()
                    .id("export-recipe-note")
                    .role(Role::Status)
                    .text_size(px(12.0))
                    .text_color(theme.ink_muted)
                    .child(note)
            }))
            .into_any_element()
    }

    /// The name that saves the sheet's own choices; a picked recipe is already saved.
    pub(crate) fn recipe_saver(
        &self,
        exporting: &Exporting,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if exporting.recipe.is_some() {
            return None;
        }
        let theme = &self.theme;
        let named = !exporting.name.read(cx).text().trim().is_empty();
        let save = pill("Save Recipe", false, theme)
            .when(!named, |save| save.opacity(0.5))
            .on_click(cx.listener(|this, _, _, cx| this.save_recipe(cx)));
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(theme::space(1)))
                .on_action(cx.listener(|this, _: &Submit, _, cx| this.save_recipe(cx)))
                .child(div().w(px(NAME_WIDTH)).child(exporting.name.clone()))
                .child(save)
                .into_any_element(),
        )
    }
}
