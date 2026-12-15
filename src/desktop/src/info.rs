//! The Camera & Location rows the info inspector shows, read off the UI thread and
//! worded as the Mac app's `InfoPanelVM.cameraLocationRows` words them.
use std::{
    fs::File,
    io::{Seek, SeekFrom},
    num::NonZeroUsize,
    path::Path,
};

use raw_core::api::Exif;
use rawler::rawsource::RawSource;

use crate::library::{MediaKind, Photo};

pub const MISSING: &str = "—";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: &'static str,
    pub label: &'static str,
    pub value: String,
}

/// What a file's headers say; every field the file doesn't carry is `None`.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub exif: Exif,
    /// Pixel size the right way up, as the photo is shown.
    pub size: Option<(u32, u32)>,
}

pub fn read(photo: &Photo) -> Facts {
    match photo.kind {
        MediaKind::Raw => read_raw(&photo.path),
        MediaKind::Raster => read_raster(&photo.path),
    }
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

/// Paged, so a RAW on a network share reads only the headers these rows need.
fn read_raw(path: &Path) -> Facts {
    let extension = extension(path);
    let Ok(mut file) = File::open(path) else {
        return Facts::default();
    };
    let Some(length) = file
        .seek(SeekFrom::End(0))
        .ok()
        .and_then(|length| usize::try_from(length).ok())
        .and_then(NonZeroUsize::new)
    else {
        return Facts::default();
    };
    let paged = raw_core::paged_file::PagedFile::new(file, length);
    let exif =
        raw_core::api::read_exif_from(RawSource::new_lazy(&paged), &extension).unwrap_or_default();
    let source = RawSource::new_lazy(&paged).with_path(format!("rawfile.{extension}"));
    let size = raw_core::raw_dimensions::from_source(&source)
        .ok()
        .map(|[width, height]| (width, height));
    Facts { exif, size }
}

fn read_raster(path: &Path) -> Facts {
    let exif = std::fs::read(path)
        .ok()
        .and_then(|bytes| raw_core::api::read_raster_exif(&bytes).ok())
        .unwrap_or_default();
    let size = image::ImageReader::open(path)
        .ok()
        .and_then(|reader| reader.with_guessed_format().ok())
        .and_then(|reader| reader.into_dimensions().ok())
        .map(|(width, height)| {
            if exif.orientation.swaps_wh() {
                (height, width)
            } else {
                (width, height)
            }
        });
    Facts { exif, size }
}

/// Body, Taken, Lens, Aperture, Shutter, ISO, Focal, Dimensions, Coords, Size, Folder:
/// the Mac's order, with "—" where the file says nothing so every photo has the same rows.
pub fn rows(facts: &Facts, photo: &Photo) -> Vec<Row> {
    let exif = &facts.exif;
    let or_missing = |value: Option<String>| value.unwrap_or_else(|| MISSING.to_owned());
    let lens = exif.lens_model.clone().or_else(|| exif.lens_make.clone());
    let dimensions = facts
        .size
        .map(|(width, height)| format!("{width} × {height}"));
    let folder = photo
        .path
        .parent()
        .map(|folder| folder.display().to_string());
    let row = |id, label, value| Row { id, label, value };
    let mut rows = vec![
        row(
            "body",
            "Body",
            body(exif.camera_make.as_deref(), exif.camera_model.as_deref()),
        ),
        row(
            "taken",
            "Taken",
            or_missing(exif.captured_at.as_deref().map(taken)),
        ),
        row("lens", "Lens", or_missing(lens)),
        row(
            "aperture",
            "Aperture",
            or_missing(
                exif.aperture
                    .filter(|f| *f > 0.0)
                    .map(|f| format!("f/{f:.1}")),
            ),
        ),
        row(
            "shutter",
            "Shutter",
            or_missing(exif.shutter_s.map(|seconds| shutter(f64::from(seconds)))),
        ),
        row(
            "iso",
            "ISO",
            or_missing(exif.iso.filter(|iso| *iso > 0).map(|iso| iso.to_string())),
        ),
        row(
            "focal",
            "Focal",
            or_missing(
                exif.focal_mm
                    .filter(|mm| *mm > 0.0)
                    .map(|mm| format!("{mm:.0} mm")),
            ),
        ),
        row("dimensions", "Dimensions", or_missing(dimensions)),
        row(
            "coords",
            "Coords",
            or_missing(
                exif.gps
                    .map(|gps| format!("{:.6}°, {:.6}°", gps.lat_deg, gps.lon_deg)),
            ),
        ),
        row("size", "Size", file_size(photo.size)),
    ];
    if let Some(folder) = folder {
        rows.push(row("folder", "Folder", folder));
    }
    rows
}

/// Make and Model in one row, without repeating a make the model already starts with.
pub fn body(make: Option<&str>, model: Option<&str>) -> String {
    let make = make.map(str::trim).filter(|make| !make.is_empty());
    let model = model.map(str::trim).filter(|model| !model.is_empty());
    match (make, model) {
        (Some(make), Some(model)) if model.starts_with(&format!("{make} ")) => model.to_owned(),
        (Some(make), Some(model)) => format!("{make} {model}"),
        (Some(only), None) | (None, Some(only)) => only.to_owned(),
        (None, None) => MISSING.to_owned(),
    }
}

/// "2026:12:14 10:22:33" as "2026-12-14 10:22:33": only the date's colons change.
pub fn taken(exif_date: &str) -> String {
    let trimmed = exif_date.trim();
    trimmed
        .char_indices()
        .map(|(at, character)| match (at, character) {
            (4 | 7, ':') => '-',
            _ => character,
        })
        .collect()
}

/// "1/250 s" under a second, else "2 s" or "2.5 s".
pub fn shutter(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        return MISSING.to_owned();
    }
    if seconds >= 1.0 {
        return if (seconds - seconds.round()).abs() < 0.05 {
            format!("{seconds:.0} s")
        } else {
            format!("{seconds:.1} s")
        };
    }
    format!("1/{} s", (1.0 / seconds).round() as u64)
}

/// Decimal units without trailing zeros, as the Mac app's file-style `ByteCountFormatter` shows them.
pub fn file_size(bytes: u64) -> String {
    const UNITS: [(&str, u64, usize); 3] = [
        ("GB", 1_000_000_000, 2),
        ("MB", 1_000_000, 1),
        ("KB", 1_000, 0),
    ];
    if bytes == 0 {
        return "Zero KB".to_owned();
    }
    UNITS
        .iter()
        .find(|(_, scale, _)| bytes >= *scale)
        .map_or_else(
            || format!("{bytes} bytes"),
            |(unit, scale, places)| {
                let number = format!("{:.*}", *places, bytes as f64 / *scale as f64);
                let number = if number.contains('.') {
                    number.trim_end_matches('0').trim_end_matches('.')
                } else {
                    &number
                };
                format!("{number} {unit}")
            },
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_folds_make_into_model_once() {
        assert_eq!(body(Some("Canon"), Some("Canon EOS R5")), "Canon EOS R5");
        assert_eq!(body(Some("DJI"), Some("FC8482")), "DJI FC8482");
        assert_eq!(body(None, Some("X100V")), "X100V");
        assert_eq!(body(Some(" "), None), MISSING);
    }

    #[test]
    fn values_read_as_the_mac_writes_them() {
        assert_eq!(taken("2026:12:14 10:22:33"), "2026-12-14 10:22:33");
        assert_eq!(shutter(1.0 / 250.0), "1/250 s");
        assert_eq!(shutter(2.0), "2 s");
        assert_eq!(shutter(2.5), "2.5 s");
        assert_eq!(file_size(24_300_000), "24.3 MB");
        assert_eq!(file_size(512_000), "512 KB");
        assert_eq!(file_size(1_234_000_000), "1.23 GB");
        assert_eq!(file_size(12), "12 bytes");
    }

    #[test]
    fn a_photo_without_exif_keeps_every_row() {
        let photo = Photo {
            path: "/photos/2026/a.jpg".into(),
            name: "a.jpg".into(),
            kind: MediaKind::Raster,
            modified_ns: 0,
            size: 2_000_000,
            sidecar: None,
        };
        let rows = rows(&Facts::default(), &photo);
        let labels: Vec<&str> = rows.iter().map(|row| row.label).collect();
        assert_eq!(
            labels,
            [
                "Body",
                "Taken",
                "Lens",
                "Aperture",
                "Shutter",
                "ISO",
                "Focal",
                "Dimensions",
                "Coords",
                "Size",
                "Folder"
            ]
        );
        assert_eq!(rows[0].value, MISSING);
        assert_eq!(rows[9].value, "2 MB");
        assert_eq!(rows[10].value, "/photos/2026");
    }
}
