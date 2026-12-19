//! What the Info panel's CAMERA & LOCATION grid lists for a photo, formatted the way the
//! Apple app formats it (InfoPanelVM.cameraLocationRows, ImageMetadataReader+Exif).
use std::{fs::File, io::Seek, io::SeekFrom, num::NonZeroUsize, path::Path};

use rawler::rawsource::RawSource;

use crate::library::{MediaKind, Photo};

const MISSING: &str = "\u{2014}";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PhotoInfo {
    pub rows: Vec<(&'static str, String)>,
    /// The oriented pixel size; zoom's 100% is measured against it.
    pub dimensions: Option<(u32, u32)>,
    /// One line for under the photo's name: camera, lens setting, exposure and day.
    pub caption: String,
}

/// Reads only the file's headers: RAWs through a paged file, rasters through their header.
pub fn read(photo: &Photo) -> PhotoInfo {
    let (exif, dimensions) = header(&photo.path, photo.kind).unwrap_or_default();
    let folder = photo
        .path
        .parent()
        .and_then(|folder| folder.file_name())
        .map(|name| name.to_string_lossy().into_owned());
    rows(exif.as_ref(), dimensions, photo.size, folder)
}

/// The EXIF capture time, as "YYYY:MM:DD HH:MM:SS".
pub(crate) fn captured_at(path: &Path) -> Option<String> {
    let kind = crate::library::media_kind(path)?;
    let (exif, _) = header(path, kind).ok()?;
    exif?.captured_at
}

type Header = (Option<raw_core::api::Exif>, Option<(u32, u32)>);

fn paged(path: &Path) -> Result<raw_core::paged_file::PagedFile<File>, String> {
    let mut file = File::open(path).map_err(|error| error.to_string())?;
    let length = file
        .seek(SeekFrom::End(0))
        .ok()
        .and_then(|length| usize::try_from(length).ok())
        .and_then(NonZeroUsize::new)
        .ok_or("empty file")?;
    Ok(raw_core::paged_file::PagedFile::new(file, length))
}

fn extension(path: &Path) -> &str {
    path.extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
}

/// The capture time as "YYYY:MM:DD HH:MM:SS" and the camera's model, read from the file.
pub(crate) fn taken(photo: &Photo) -> (Option<String>, String) {
    let exif = paged(&photo.path).ok().and_then(|paged| match photo.kind {
        MediaKind::Raw => {
            raw_core::api::read_exif_from(RawSource::new_lazy(&paged), extension(&photo.path)).ok()
        }
        MediaKind::Raster => raw_core::api::read_raster_exif_from(RawSource::new_lazy(&paged)).ok(),
    });
    exif.map(|exif| {
        (
            exif.captured_at,
            exif.camera_model.or(exif.camera_make).unwrap_or_default(),
        )
    })
    .unwrap_or_default()
}

/// The camera details and the oriented pixel size, as the Mac's ImageIO reports them.
fn header(path: &Path, kind: MediaKind) -> Result<Header, String> {
    let extension = extension(path);
    let paged = paged(path)?;
    Ok(match kind {
        MediaKind::Raw => (
            raw_core::api::read_exif_from(RawSource::new_lazy(&paged), extension).ok(),
            raw_core::raw_dimensions::from_source(
                &RawSource::new_lazy(&paged).with_path(format!("rawfile.{extension}")),
            )
            .ok()
            .map(|[width, height]| (width, height)),
        ),
        MediaKind::Raster => {
            let exif = raw_core::api::read_raster_exif_from(RawSource::new_lazy(&paged)).ok();
            // The container's own orientation (JPEG, TIFF, PNG, WebP), as decoding applies it.
            let dimensions = File::open(path)
                .ok()
                .map(std::io::BufReader::new)
                .and_then(|mut reader| {
                    raw_core::raster::probe_raster_metadata_reader(&mut reader).ok()
                })
                .map(|probe| match probe.orientation {
                    Some(5..=8) => (probe.height, probe.width),
                    _ => (probe.width, probe.height),
                });
            (exif, dimensions)
        }
    })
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
        dimensions,
        caption: exif.map(caption).unwrap_or_default(),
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

fn caption(exif: &raw_core::api::Exif) -> String {
    let day = exif
        .captured_at
        .as_deref()
        .and_then(crate::arranging::seconds)
        .map(|seconds| crate::maple_trash::Day::of_seconds(seconds).long());
    [
        exif.camera_model.clone(),
        exif.focal_mm.map(|mm| format!("{mm:.0} mm")),
        exif.aperture.map(|f| format!("f/{f:.1}")),
        exif.shutter_s
            .map(shutter)
            .filter(|shutter| shutter != MISSING)
            .map(|shutter| shutter.trim_end_matches(" s").to_owned()),
        exif.iso.map(|iso| format!("ISO {iso}")),
        day,
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" \u{b7} ")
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
pub(crate) fn file_size(bytes: u64) -> String {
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
