//! Imported Adobe lens profiles. The core keeps a profile only for the life of the
//! process, so its exact bytes are stored under their digest (`LensProfiles/<id>.lcp`,
//! the folder the WinUI app used) and registered again before a photo that names it
//! is developed.
use std::{
    io::Read,
    path::{Path, PathBuf},
};

use raw_core::{
    lens_profile::{self, ProfileRef},
    RawImage,
};

const LIMIT: u64 = 32 * 1024 * 1024;

pub(crate) fn folder() -> Option<PathBuf> {
    Some(crate::presets::folder()?.parent()?.join("LensProfiles"))
}

fn stored(folder: &Path, reference: &str) -> Option<PathBuf> {
    match lens_profile::parse_reference(reference) {
        Ok(ProfileRef::Lcp { id, .. }) => Some(folder.join(format!("{id}.lcp"))),
        _ => None,
    }
}

fn bounded(file: &Path) -> Result<String, String> {
    let failed = |error: std::io::Error| format!("The lens profile could not be read: {error}");
    let mut text = String::new();
    std::fs::File::open(file)
        .map_err(failed)?
        .take(LIMIT + 1)
        .read_to_string(&mut text)
        .map_err(failed)?;
    if text.len() as u64 > LIMIT {
        return Err("The lens profile is larger than 32 MB.".into());
    }
    Ok(text)
}

/// A profile that resolved against the photo it was imported for.
#[derive(Clone, Debug)]
pub(crate) struct Imported {
    pub reference: String,
    pub approximations: Vec<String>,
    text: String,
}

impl Imported {
    /// The reference recording that the reported approximations were accepted.
    pub(crate) fn acknowledged(&self) -> String {
        self.reference.replacen("lcp1:", "lcp1-ack:", 1)
    }

    /// Stored under its digest, so the same file imported twice is kept once.
    pub(crate) fn keep(&self, folder: &Path) -> Result<(), String> {
        let failed = |error: std::io::Error| format!("The lens profile could not be kept: {error}");
        let Some(target) = stored(folder, &self.reference) else {
            return Err("The lens profile has no reference.".into());
        };
        if target.exists() {
            return Ok(());
        }
        std::fs::create_dir_all(folder).map_err(failed)?;
        let staged = maple_sidecar::shared_temp_file(folder).map_err(failed)?;
        std::fs::write(staged.path(), &self.text).map_err(failed)?;
        staged
            .persist(&target)
            .map(drop)
            .map_err(|error| failed(error.error))
    }
}

/// Registers the file and resolves it against `raw`; a profile for another camera or
/// lens is refused with the resolver's reason.
pub(crate) fn import(file: &Path, raw: &RawImage) -> Result<Imported, String> {
    let text = bounded(file)?;
    let registered = lens_profile::register(&text)?;
    let reference = registered["reference"]
        .as_str()
        .ok_or("The lens profile did not register.")?
        .to_owned();
    let resolution = lens_profile::resolve_for_raw(raw, &reference)?
        .ok_or("This photo carries its own lens corrections.")?;
    Ok(Imported {
        reference,
        approximations: resolution.approximations,
        text,
    })
}

/// Makes an imported profile resolvable in this process. A profile that is not stored
/// here is left for the resolver to report.
pub(crate) fn restore(folder: Option<&Path>, reference: &str) {
    let text = folder
        .and_then(|folder| stored(folder, reference))
        .and_then(|file| bounded(&file).ok());
    if let Some(text) = text {
        let _ = lens_profile::register(&text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use raw_core::{
        image::{CfaPattern, ExifOrientation},
        lens_profile::LensMetadata,
    };

    const PROFILE: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:r="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:p="http://ns.adobe.com/photoshop/1.0/" xmlns:c="http://ns.adobe.com/photoshop/1.0/camera-profile">
      <r:RDF><r:Description><p:CameraProfiles><r:Seq><r:li c:Make="Maple Test" c:Model="Synthetic" c:Lens="Prime"
        c:CameraRawProfile="True" c:SensorFormatFactor="1" c:FocalLength="35" c:ApertureValue="4" c:FocusDistance="4" c:ImageWidth="8" c:ImageLength="8">
        <c:PerspectiveModel c:Version="2" c:RadialDistortParam1="0.1"><c:VignetteModel c:VignetteModelParam1="-0.2"/></c:PerspectiveModel>
      </r:li></r:Seq></p:CameraProfiles></r:Description></r:RDF></x:xmpmeta>"#;

    fn raw(model: &str) -> RawImage {
        RawImage {
            width: 8,
            height: 8,
            cfa: CfaPattern::LinearRgb,
            black_level: [0; 4],
            white_level: 65535,
            raw_data: vec![12000; 8 * 8 * 3],
            as_shot_neutral: [1.0; 3],
            as_shot_cct: None,
            camera_make: "Maple Test".into(),
            camera_model: model.into(),
            unique_camera_model: None,
            color_matrices: Default::default(),
            forward_matrices: Default::default(),
            individual_calibrations: Default::default(),
            orientation: ExifOrientation::Normal,
            baseline_exposure: 0.0,
            hsm_data: Default::default(),
            plt: None,
            profile_tone_curve: None,
            profile_gain_table_map: None,
            crop_rect: None,
            iso: 100,
            noise_profile: None,
            sensor_gain_maps: None,
            opcode_list3: None,
            opcode_skips: Vec::new(),
            aperture: Some(4.0),
            focal_length: Some(35.0),
            lens_metadata: LensMetadata {
                lens_model: Some("Prime".into()),
                focus_m: Some(4.0),
                ..Default::default()
            },
        }
    }

    #[test]
    fn an_imported_profile_is_kept_and_found_again_by_a_later_run() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("prime.lcp");
        std::fs::write(&file, PROFILE).unwrap();
        let photo = raw("Synthetic");
        let imported = import(&file, &photo).unwrap();
        assert!(imported.approximations.is_empty());
        assert!(imported.acknowledged().starts_with("lcp1-ack:"));
        let store = folder.path().join("LensProfiles");
        imported.keep(&store).unwrap();
        imported.keep(&store).unwrap();
        lens_profile::clear_cache().unwrap();
        assert!(lens_profile::resolve_for_raw(&photo, &imported.reference).is_err());
        restore(Some(&store), &imported.reference);
        let found = lens_profile::resolve_for_raw(&photo, &imported.reference)
            .unwrap()
            .unwrap();
        assert!(found.calibration.distortion.is_some());
    }

    #[test]
    fn only_an_imported_reference_names_a_stored_file() {
        let folder = Path::new("/profiles");
        let id = "a".repeat(64);
        assert_eq!(
            stored(folder, &format!("lcp1-ack:{id}")),
            Some(folder.join(format!("{id}.lcp")))
        );
        assert_eq!(stored(folder, "lensfun1:canon/ef-50@canon-ef"), None);
        assert_eq!(stored(folder, ""), None);
        assert_eq!(stored(folder, "lcp1:../../escape"), None);
    }

    #[test]
    fn an_oversized_or_missing_file_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        assert!(bounded(&folder.path().join("none.lcp")).is_err());
        let large = folder.path().join("large.lcp");
        std::fs::write(&large, vec![b'a'; LIMIT as usize + 1]).unwrap();
        assert_eq!(
            bounded(&large).unwrap_err(),
            "The lens profile is larger than 32 MB."
        );
    }
}
