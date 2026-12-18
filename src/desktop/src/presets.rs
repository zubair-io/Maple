//! Develop presets, in the document every Maple app reads (`Preset.swift`,
//! `PresetStore.swift`): a named sparse set of settings keyed by the canonical field
//! names. Applying one changes only the fields it names; keys this app does not know
//! stay in the file and are skipped.
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use maple_sidecar::controls::Control;
use raw_core::types::adjustment::{AdjustmentModel, Profile, ToneCurveMode};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const SCHEMA_VERSION: u32 = 1;
const NAME_MAX: usize = 120;
const IMPORT_LIMIT: u64 = 4 * 1024 * 1024;
const BUILT_IN: &str = include_str!(
    "../../apple/Packages/MapleCore/Sources/MapleRender/Resources/builtin-presets.json"
);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Preset {
    pub id: String,
    #[serde(rename = "schemaVersion")]
    pub schema_version: u32,
    pub name: String,
    pub fields: BTreeMap<String, Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
    #[serde(skip)]
    pub built_in: bool,
}

#[derive(Deserialize)]
struct Bundle {
    presets: Vec<Preset>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    Name,
    Nothing,
    Taken(String),
    BuiltIn(String),
    Unreadable,
    Disk(String),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::Name => write!(
                f,
                "Preset names must be 1\u{2013}{NAME_MAX} printable characters."
            ),
            Refusal::Nothing => {
                f.write_str("No edited settings to save \u{2014} adjust something first.")
            }
            Refusal::Taken(name) => {
                write!(f, "A preset named \u{201c}{name}\u{201d} already exists.")
            }
            Refusal::BuiltIn(name) => {
                write!(f, "\u{201c}{name}\u{201d} is a built-in preset name.")
            }
            Refusal::Unreadable => f.write_str("That file is not a Maple preset."),
            Refusal::Disk(error) => f.write_str(error),
        }
    }
}

fn scalar(value: &Value) -> bool {
    value.is_number() || value.is_string() || value.is_boolean()
}

pub(crate) fn built_ins() -> Vec<Preset> {
    serde_json::from_str::<Bundle>(BUILT_IN)
        .map(|bundle| bundle.presets)
        .unwrap_or_default()
        .into_iter()
        .map(|preset| Preset {
            built_in: true,
            ..preset
        })
        .collect()
}

pub(crate) fn normalized_name(raw: &str) -> Option<String> {
    let name = raw.trim();
    let printable = !name.chars().any(char::is_control);
    (!name.is_empty() && name.chars().count() <= NAME_MAX && printable).then(|| name.to_owned())
}

fn profile_name(profile: Profile) -> &'static str {
    match profile {
        Profile::Auto => "Auto",
        Profile::Neutral => "Neutral",
    }
}

fn curve_mode_name(mode: ToneCurveMode) -> &'static str {
    match mode {
        ToneCurveMode::PerChannel => "PerChannel",
        ToneCurveMode::RatioPreserving => "RatioPreserving",
    }
}

/// The value as its shortest decimal, so 0.3 is stored as 0.3 and not as the f32's digits.
fn number(value: f32) -> Option<Value> {
    value.to_string().parse::<f64>().ok().map(Value::from)
}

/// What "Save Preset" stores: every setting that differs from its default.
pub(crate) fn captured(model: &AdjustmentModel) -> BTreeMap<String, Value> {
    let defaults = AdjustmentModel::default();
    let numbers = Control::ALL.iter().filter_map(|control| {
        let value = control.get(model);
        (value != control.spec().default_f32)
            .then(|| Some((control.name().to_owned(), number(value)?)))
            .flatten()
    });
    let words = [
        (model.profile != defaults.profile).then(|| ("profile", profile_name(model.profile))),
        (model.tone_curve_mode != defaults.tone_curve_mode)
            .then(|| ("tone_curve_mode", curve_mode_name(model.tone_curve_mode))),
        (model.film_look != defaults.film_look).then_some(("film_look", model.film_look.as_str())),
    ]
    .into_iter()
    .flatten()
    .map(|(name, word)| (name.to_owned(), Value::from(word)));
    numbers.chain(words).collect()
}

/// The model with the preset's fields merged in, or None when it names nothing this
/// app can apply to this photo. Numbers are clamped to the field's range, and a control
/// the photo does not `take` keeps its value.
pub(crate) fn applied(
    model: &AdjustmentModel,
    fields: &BTreeMap<String, Value>,
    takes: impl Fn(Control) -> bool,
) -> Option<AdjustmentModel> {
    let mut merged = model.clone();
    let mut count = 0;
    for (name, value) in fields {
        let control = Control::ALL
            .iter()
            .find(|control| control.name() == name.as_str());
        let took = match (control, name.as_str(), value) {
            (Some(control), _, _) if !takes(*control) => false,
            (Some(control), _, Value::Number(number)) => number
                .as_f64()
                .filter(|number| number.is_finite())
                .is_some_and(|number| {
                    let (min, max) = control.spec().range;
                    control
                        .set(&mut merged, (number as f32).clamp(min, max))
                        .is_ok()
                }),
            (None, "profile", Value::String(word)) => [Profile::Auto, Profile::Neutral]
                .into_iter()
                .find(|profile| profile_name(*profile) == word)
                .map(|profile| merged.profile = profile)
                .is_some(),
            (None, "tone_curve_mode", Value::String(word)) => {
                [ToneCurveMode::PerChannel, ToneCurveMode::RatioPreserving]
                    .into_iter()
                    .find(|mode| curve_mode_name(*mode) == word)
                    .map(|mode| merged.tone_curve_mode = mode)
                    .is_some()
            }
            (None, "film_look", Value::String(word)) => {
                merged.film_look.clone_from(word);
                true
            }
            _ => false,
        };
        count += usize::from(took);
    }
    (count > 0).then_some(merged)
}

/// `MAPLE_SETTINGS_DIR` moves the presets with the settings, so a test starts clean.
pub(crate) fn folder() -> Option<PathBuf> {
    if let Some(folder) = std::env::var_os("MAPLE_SETTINGS_DIR") {
        return Some(PathBuf::from(folder).join("Presets"));
    }
    let home = || std::env::var_os("HOME").map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        home().map(|home| home.join("Library/Application Support"))
    } else if cfg!(target_os = "windows") {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| home().map(|home| home.join(".local/share")))
    };
    base.map(|base| base.join("Maple").join("Presets"))
}

/// An id becomes a file name, so only the characters of a UUID are let through.
fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|letter| letter.is_ascii_hexdigit() || letter == '-')
}

fn read(path: &Path) -> Option<Preset> {
    let preset: Preset = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    let stem = path.file_stem()?.to_str()?;
    (safe_id(&preset.id) && preset.id == stem && preset.fields.values().all(scalar))
        .then_some(preset)
}

/// The saved presets by name. A file that does not read as a preset is left where it is.
pub(crate) fn saved(folder: &Path) -> Vec<Preset> {
    let mut presets: Vec<Preset> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
        })
        .filter_map(|path| read(&path))
        .collect();
    presets.sort_by_key(|preset| preset.name.to_lowercase());
    presets
}

fn free_name(folder: &Path, raw_name: &str, except: Option<&str>) -> Result<String, Refusal> {
    let name = normalized_name(raw_name).ok_or(Refusal::Name)?;
    let same = |preset: &Preset| preset.name.to_lowercase() == name.to_lowercase();
    if built_ins().iter().any(same) {
        return Err(Refusal::BuiltIn(name));
    }
    let taken = saved(folder)
        .iter()
        .any(|preset| Some(preset.id.as_str()) != except && same(preset));
    if taken {
        return Err(Refusal::Taken(name));
    }
    Ok(name)
}

fn disk(error: std::io::Error) -> Refusal {
    Refusal::Disk(error.to_string())
}

fn written(preset: &Preset, file: &Path) -> Result<(), Refusal> {
    let folder = file.parent().unwrap_or(Path::new("."));
    let json = serde_json::to_string_pretty(preset).map_err(|error| disk(error.into()))?;
    fs::create_dir_all(folder).map_err(disk)?;
    let mut staged = tempfile::NamedTempFile::new_in(folder).map_err(disk)?;
    staged.write_all(json.as_bytes()).map_err(disk)?;
    staged
        .persist(file)
        .map(|_| ())
        .map_err(|error| disk(error.error))
}

fn kept(folder: &Path, preset: Preset) -> Result<Preset, Refusal> {
    if preset.fields.is_empty() {
        return Err(Refusal::Nothing);
    }
    written(&preset, &folder.join(format!("{}.json", preset.id)))?;
    Ok(preset)
}

pub(crate) fn save(
    folder: &Path,
    raw_name: &str,
    fields: BTreeMap<String, Value>,
) -> Result<Preset, Refusal> {
    let preset = Preset {
        id: uuid::Uuid::new_v4().to_string(),
        schema_version: SCHEMA_VERSION,
        name: free_name(folder, raw_name, None)?,
        fields,
        extra: BTreeMap::new(),
        built_in: false,
    };
    kept(folder, preset)
}

pub(crate) fn rename(folder: &Path, id: &str, raw_name: &str) -> Result<Preset, Refusal> {
    let current = saved(folder)
        .into_iter()
        .find(|preset| preset.id == id)
        .ok_or(Refusal::Unreadable)?;
    let name = free_name(folder, raw_name, Some(id))?;
    kept(folder, Preset { name, ..current })
}

/// Takes a preset document from anywhere into the store under a fresh id, as a saved
/// preset whatever the file says of itself.
pub(crate) fn imported(folder: &Path, file: &Path) -> Result<Preset, Refusal> {
    let size = fs::metadata(file).map_err(disk)?.len();
    if size > IMPORT_LIMIT {
        return Err(Refusal::Unreadable);
    }
    let read: Preset = serde_json::from_str(&fs::read_to_string(file).map_err(disk)?)
        .map_err(|_| Refusal::Unreadable)?;
    if !read.fields.values().all(scalar) {
        return Err(Refusal::Unreadable);
    }
    let name = free_name(folder, &read.name, None)?;
    kept(
        folder,
        Preset {
            id: uuid::Uuid::new_v4().to_string(),
            name,
            built_in: false,
            ..read
        },
    )
}

pub(crate) fn exported(preset: &Preset, file: &Path) -> Result<(), Refusal> {
    written(preset, file)
}

pub(crate) fn delete(folder: &Path, id: &str) -> Result<(), String> {
    if !safe_id(id) {
        return Err("Invalid preset id.".to_owned());
    }
    fs::remove_file(folder.join(format!("{id}.json"))).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(json: &str) -> BTreeMap<String, Value> {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn the_bundled_presets_are_the_five_every_app_ships() {
        let names: Vec<String> = built_ins().into_iter().map(|preset| preset.name).collect();
        assert_eq!(
            names,
            [
                "Flat",
                "High Contrast",
                "Monochrome",
                "No Sharpening",
                "No Color NR"
            ]
        );
        assert!(built_ins().iter().all(|preset| preset.built_in));
        assert!(built_ins().iter().all(|preset| applied(
            &AdjustmentModel::default(),
            &preset.fields,
            |_| true
        )
        .is_some()));
    }

    #[test]
    fn capture_keeps_only_what_differs_from_the_defaults() {
        assert!(captured(&AdjustmentModel::default()).is_empty());
        let model = AdjustmentModel {
            contrast: 30.0,
            exposure: 0.3,
            profile: Profile::Neutral,
            film_look: "portra-400".to_owned(),
            ..AdjustmentModel::default()
        };
        assert_eq!(
            captured(&model),
            fields(
                r#"{"contrast":30.0,"exposure":0.3,"profile":"Neutral","film_look":"portra-400"}"#
            )
        );
    }

    #[test]
    fn applying_merges_named_fields_clamps_them_and_skips_the_unknown() {
        let model = AdjustmentModel {
            exposure: 1.0,
            ..AdjustmentModel::default()
        };
        let merged = applied(
            &model,
            &fields(r#"{"contrast":500,"profile":"Neutral","from_the_future":1,"saturation":"x"}"#),
            |_| true,
        )
        .unwrap();
        assert_eq!(merged.exposure, 1.0);
        assert_eq!(merged.contrast, 100.0);
        assert_eq!(merged.profile, Profile::Neutral);
        assert_eq!(merged.saturation, model.saturation);
        let nothing = |json| applied(&model, &fields(json), |_| true);
        assert_eq!(nothing(r#"{"from_the_future":1}"#), None);
        assert_eq!(nothing(r#"{"profile":"Vivid"}"#), None);
    }

    #[test]
    fn a_control_the_photo_does_not_take_keeps_its_value() {
        let model = AdjustmentModel::default();
        let raster = |control| control != Control::Contrast;
        let merged = applied(&model, &fields(r#"{"contrast":40,"exposure":0.5}"#), raster).unwrap();
        assert_eq!(merged.contrast, model.contrast);
        assert_eq!(merged.exposure, 0.5);
        assert_eq!(applied(&model, &fields(r#"{"contrast":40}"#), raster), None);
    }

    #[test]
    fn a_saved_preset_reads_back_and_names_cannot_repeat() {
        let folder = tempfile::tempdir().unwrap();
        let warm = fields(r#"{"temperature":6500,"contrast":12.5}"#);
        let saved_preset = save(folder.path(), "  Warm  ", warm.clone()).unwrap();
        assert_eq!(saved_preset.name, "Warm");
        assert_eq!(saved(folder.path()), std::slice::from_ref(&saved_preset));
        assert_eq!(
            save(folder.path(), "warm", warm.clone()),
            Err(Refusal::Taken("warm".to_owned()))
        );
        assert_eq!(
            save(folder.path(), "flat", warm.clone()),
            Err(Refusal::BuiltIn("flat".to_owned()))
        );
        assert_eq!(save(folder.path(), " \n ", warm), Err(Refusal::Name));
        assert_eq!(
            save(folder.path(), "Empty", BTreeMap::new()),
            Err(Refusal::Nothing)
        );
        delete(folder.path(), &saved_preset.id).unwrap();
        assert!(saved(folder.path()).is_empty());
    }

    #[test]
    fn a_document_from_another_app_keeps_what_this_one_does_not_know() {
        let folder = tempfile::tempdir().unwrap();
        let id = "0f0e0d0c-0b0a-4908-8706-050403020100";
        let document = format!(
            r#"{{"id":"{id}","schemaVersion":2,"name":"Later","fields":{{"contrast":5,"new_field":"on"}},"author":{{"app":"web"}}}}"#
        );
        fs::write(folder.path().join(format!("{id}.json")), &document).unwrap();
        fs::write(folder.path().join("copy.json"), &document).unwrap();
        fs::write(folder.path().join("broken.json"), "{").unwrap();
        let read = saved(folder.path());
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].extra["author"]["app"], "web");
        let again: Value = serde_json::from_str(&serde_json::to_string(&read[0]).unwrap()).unwrap();
        assert_eq!(again, serde_json::from_str::<Value>(&document).unwrap());
        assert!(delete(folder.path(), "../outside").is_err());
    }

    #[test]
    fn a_rename_keeps_the_file_and_refuses_a_name_in_use() {
        let folder = tempfile::tempdir().unwrap();
        let warm = save(folder.path(), "Warm", fields(r#"{"exposure": 0.5}"#)).unwrap();
        save(folder.path(), "Cool", fields(r#"{"exposure": -0.5}"#)).unwrap();
        assert_eq!(
            rename(folder.path(), &warm.id, "cool"),
            Err(Refusal::Taken("cool".to_owned()))
        );
        let renamed = rename(folder.path(), &warm.id, " Warmer ").unwrap();
        assert_eq!(
            (renamed.id.as_str(), renamed.name.as_str()),
            (warm.id.as_str(), "Warmer")
        );
        assert_eq!(
            rename(folder.path(), &warm.id, "warmer").unwrap().name,
            "warmer"
        );
        assert_eq!(saved(folder.path()).len(), 2);
    }

    #[test]
    fn an_exported_preset_imports_under_a_new_id_with_its_unknown_keys() {
        let folder = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let file = elsewhere.path().join("Warm.json");
        let warm = Preset {
            extra: fields(r#"{"author": "someone"}"#),
            ..save(folder.path(), "Warm", fields(r#"{"exposure": 0.5}"#)).unwrap()
        };
        exported(&warm, &file).unwrap();
        assert_eq!(
            imported(folder.path(), &file),
            Err(Refusal::Taken("Warm".to_owned()))
        );
        delete(folder.path(), &warm.id).unwrap();
        let back = imported(folder.path(), &file).unwrap();
        assert_ne!(back.id, warm.id);
        assert_eq!((&back.fields, &back.extra), (&warm.fields, &warm.extra));
        assert_eq!(saved(folder.path()), vec![back]);
        fs::write(&file, "not a preset").unwrap();
        assert_eq!(imported(folder.path(), &file), Err(Refusal::Unreadable));
    }
}
