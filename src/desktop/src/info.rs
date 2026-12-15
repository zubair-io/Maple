//! What the Info panel's CAMERA & LOCATION grid lists for a photo, formatted the way the
//! Apple app formats it (InfoPanelVM.cameraLocationRows, ImageMetadataReader+Exif).
use std::{fs::File, io::Seek, io::SeekFrom, num::NonZeroUsize, path::Path};

use rawler::rawsource::RawSource;

use crate::library::{MediaKind, Photo};

const MISSING: &str = "\u{2014}";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PhotoInfo {
    pub rows: Vec<(&'static str, String)>,
}

/// Reads only the file's headers: RAWs through a paged file, rasters through their header.
pub fn read(photo: &Photo) -> PhotoInfo {
    let exif = header_exif(&photo.path, photo.kind).ok();
    let dimensions = match photo.kind {
        MediaKind::Raster => image::image_dimensions(&photo.path).ok(),
        MediaKind::Raw => None,
    };
    let folder = photo
        .path
        .parent()
        .and_then(|folder| folder.file_name())
        .map(|name| name.to_string_lossy().into_owned());
    rows(exif.as_ref(), dimensions, photo.size, folder)
}

fn header_exif(path: &Path, kind: MediaKind) -> Result<raw_core::api::Exif, String> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default();
    let mut file = File::open(path).map_err(|error| error.to_string())?;
    let length = file
        .seek(SeekFrom::End(0))
        .ok()
        .and_then(|length| usize::try_from(length).ok())
        .and_then(NonZeroUsize::new)
        .ok_or("empty file")?;
    let paged = raw_core::paged_file::PagedFile::new(file, length);
    let source = RawSource::new_lazy(&paged);
    match kind {
        MediaKind::Raw => raw_core::api::read_exif_from(source, extension),
        MediaKind::Raster => raw_core::api::read_jpeg_exif_from(source),
    }
    .map_err(|error| error.to_string())
}

pub fn rows(
    exif: Option<&raw_core::api::Exif>,
    dimensions: Option<(u32, u32)>,
    size: u64,
    folder: Option<String>,
) -> PhotoInfo {
    let or_missing = |value: Option<String>| value.unwrap_or_else(|| MISSING.to_owned());
    let body =
        exif.and_then(
            |exif| match (exif.camera_make.as_deref(), exif.camera_model.as_deref()) {
                (Some(make), Some(model)) if model.starts_with(&format!("{make} ")) => {
                    Some(model.to_owned())
                }
                (Some(make), Some(model)) => Some(format!("{make} {model}")),
                (Some(only), None) | (None, Some(only)) => Some(only.to_owned()),
                (None, None) => None,
            },
        );
    let lens = exif.and_then(|exif| exif.lens_model.clone().or_else(|| exif.lens_make.clone()));
    let coords = exif
        .and_then(|exif| exif.gps)
        .map(|gps| format!("{:.6}\u{b0}, {:.6}\u{b0}", gps.lat_deg, gps.lon_deg));
    PhotoInfo {
        rows: [
            ("Body", or_missing(body)),
            (
                "Taken",
                or_missing(exif.and_then(|exif| exif.captured_at.as_deref().map(exif_date))),
            ),
            ("Lens", or_missing(lens)),
            (
                "Aperture",
                or_missing(
                    exif.and_then(|exif| exif.aperture)
                        .map(|f| format!("f/{f:.1}")),
                ),
            ),
            (
                "Shutter",
                or_missing(exif.and_then(|exif| exif.shutter_s).map(shutter)),
            ),
            (
                "ISO",
                or_missing(exif.and_then(|exif| exif.iso).map(|iso| iso.to_string())),
            ),
            (
                "Focal",
                or_missing(
                    exif.and_then(|exif| exif.focal_mm)
                        .map(|mm| format!("{mm:.0} mm")),
                ),
            ),
            (
                "Dimensions",
                or_missing(dimensions.map(|(width, height)| format!("{width} \u{d7} {height}"))),
            ),
            ("Coords", or_missing(coords)),
            ("Size", file_size(size)),
        ]
        .into_iter()
        .chain(folder.map(|folder| ("Folder", folder)))
        .collect(),
    }
}

/// "YYYY:MM:DD HH:MM:SS" with its date colons turned to dashes.
fn exif_date(date: &str) -> String {
    let trimmed = date.trim();
    trimmed
        .char_indices()
        .map(|(at, character)| match (at, character) {
            (4 | 7, ':') => '-',
            _ => character,
        })
        .collect()
}

/// "1/250 s" below a second, else "2 s" or "0.5 s".
fn shutter(seconds: f32) -> String {
    match seconds {
        seconds if !seconds.is_finite() || seconds <= 0.0 => MISSING.to_owned(),
        seconds if seconds >= 1.0 && (seconds - seconds.round()).abs() < 0.05 => {
            format!("{seconds:.0} s")
        }
        seconds if seconds >= 1.0 => format!("{seconds:.1} s"),
        seconds => format!("1/{} s", (1.0 / seconds).round() as u32),
    }
}

/// Decimal units, as macOS's file-size formatter writes them.
fn file_size(bytes: u64) -> String {
    let bytes = bytes as f64;
    match bytes {
        bytes if bytes < 1_000.0 => format!("{bytes:.0} bytes"),
        bytes if bytes < 1_000_000.0 => format!("{:.0} KB", bytes / 1_000.0),
        bytes if bytes < 1_000_000_000.0 => format!("{:.1} MB", bytes / 1_000_000.0),
        bytes => format!("{:.2} GB", bytes / 1_000_000_000.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_read_the_way_the_apple_app_writes_them() {
        assert_eq!(exif_date("2025:03:14 18:02:11"), "2025-03-14 18:02:11");
        assert_eq!(shutter(1.0 / 250.0), "1/250 s");
        assert_eq!(shutter(2.0), "2 s");
        assert_eq!(shutter(1.5), "1.5 s");
        assert_eq!(file_size(24_300_000), "24.3 MB");
        assert_eq!(file_size(512_000), "512 KB");
    }

    #[test]
    fn missing_values_show_a_dash_and_the_make_is_not_repeated() {
        let exif = raw_core::api::Exif {
            camera_make: Some("Canon".into()),
            camera_model: Some("Canon EOS R5".into()),
            aperture: Some(2.8),
            ..Default::default()
        };
        let info = rows(Some(&exif), None, 1_000, None);
        assert_eq!(info.rows[0], ("Body", "Canon EOS R5".to_owned()));
        assert_eq!(info.rows[3], ("Aperture", "f/2.8".to_owned()));
        assert_eq!(info.rows[2], ("Lens", MISSING.to_owned()));
        let local = rows(None, Some((6000, 4000)), 0, Some("Maui".into()));
        assert_eq!(local.rows[7].1, "6000 \u{d7} 4000");
        assert_eq!(local.rows[10], ("Folder", "Maui".to_owned()));
    }
}
