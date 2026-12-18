//! Saved export recipes, in the collection file the Windows app kept: one JSON array of
//! the core's `ExportRecipe`, replaced whole. A recipe this app cannot run is kept as it
//! is; running it says why.
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use raw_core::export_recipe::ExportRecipe;

const COLLECTION: &str = "recipes.json";

/// `MAPLE_SETTINGS_DIR` moves the recipes with the settings, so a test starts clean.
pub(crate) fn folder() -> Option<PathBuf> {
    crate::presets::folder().map(|presets| presets.with_file_name("exports"))
}

pub(crate) fn saved(folder: &Path) -> Vec<ExportRecipe> {
    fs::read_to_string(folder.join(COLLECTION))
        .ok()
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

fn store(folder: &Path, recipes: &[ExportRecipe]) -> Result<(), String> {
    let failed = |error: std::io::Error| error.to_string();
    fs::create_dir_all(folder).map_err(failed)?;
    let json = serde_json::to_string_pretty(recipes).map_err(|error| error.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(folder).map_err(failed)?;
    file.write_all(json.as_bytes()).map_err(failed)?;
    file.as_file().sync_all().map_err(failed)?;
    file.persist(folder.join(COLLECTION))
        .map(|_| ())
        .map_err(|refused| refused.error.to_string())
}

/// Adds the recipe, in place of one with its name.
pub(crate) fn save(folder: &Path, recipe: &ExportRecipe) -> Result<Vec<ExportRecipe>, String> {
    let recipes: Vec<ExportRecipe> = saved(folder)
        .into_iter()
        .filter(|kept| kept.name != recipe.name)
        .chain(std::iter::once(recipe.clone()))
        .collect();
    store(folder, &recipes).map(|()| recipes)
}

pub(crate) fn remove(folder: &Path, name: &str) -> Result<Vec<ExportRecipe>, String> {
    let recipes: Vec<ExportRecipe> = saved(folder)
        .into_iter()
        .filter(|kept| kept.name != name)
        .collect();
    store(folder, &recipes).map(|()| recipes)
}

/// A recipe file another Maple wrote.
pub(crate) fn imported(file: &Path) -> Result<ExportRecipe, String> {
    let json = fs::read_to_string(file).map_err(|error| error.to_string())?;
    ExportRecipe::parse(&json)
}

/// Writes the recipe as a file of its own, never over a file that is there.
pub(crate) fn exported(recipe: &ExportRecipe, file: &Path) -> Result<(), String> {
    let json = serde_json::to_string_pretty(recipe).map_err(|error| error.to_string())?;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(file)
        .and_then(|mut file| file.write_all(json.as_bytes()))
        .map_err(|error| error.to_string())
}

/// What a recipe makes, in a line: "JPEG, 2040 px, sRGB".
pub(crate) fn summary(recipe: &ExportRecipe) -> String {
    let size = recipe
        .max_long_edge
        .map_or_else(|| "full size".to_owned(), |edge| format!("{edge} px"));
    let profile = match recipe.output_profile.as_str() {
        "display-p3" => "Display P3",
        "srgb" => "sRGB",
        other => other,
    };
    let quality = recipe
        .quality
        .map(|quality| format!(", quality {quality}"))
        .unwrap_or_default();
    format!(
        "{}, {size}, {profile}{quality}, named {}",
        recipe.format.to_uppercase(),
        recipe.naming_template
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> ExportRecipe {
        ExportRecipe {
            name: name.into(),
            ..ExportRecipe::default()
        }
    }

    #[test]
    fn a_saved_recipe_replaces_its_namesake_and_a_removed_one_is_gone() {
        let folder = tempfile::tempdir().unwrap();
        let store = folder.path().join("exports");
        assert!(saved(&store).is_empty());
        save(&store, &named("Web")).unwrap();
        save(&store, &named("Print")).unwrap();
        let smaller = ExportRecipe {
            max_long_edge: Some(1200),
            ..named("Web")
        };
        let names = |recipes: &[ExportRecipe]| -> Vec<String> {
            recipes.iter().map(|recipe| recipe.name.clone()).collect()
        };
        assert_eq!(names(&save(&store, &smaller).unwrap()), ["Print", "Web"]);
        assert_eq!(saved(&store)[1].max_long_edge, Some(1200));
        assert_eq!(names(&remove(&store, "Print").unwrap()), ["Web"]);
        assert_eq!(fs::read_dir(&store).unwrap().count(), 1);
    }

    #[test]
    fn a_recipe_file_goes_out_and_comes_back_and_never_lands_on_a_file() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("web.json");
        let recipe = ExportRecipe {
            format: "avif".into(),
            quality: Some(60),
            ..named("Web")
        };
        exported(&recipe, &file).unwrap();
        assert_eq!(imported(&file).unwrap(), recipe);
        assert!(exported(&recipe, &file).is_err());
        fs::write(&file, "{\"name\": \"half\"}").unwrap();
        assert!(imported(&file).unwrap_err().contains("missing"));
        assert_eq!(
            summary(&recipe),
            "AVIF, full size, sRGB, quality 60, named {original}.{ext}"
        );
    }
}
