//! Export, as the Mac's Export panel: a photo developed with its adjustments into a new
//! file in a folder the user picks. An export never replaces a file: a taken name gets a
//! numbered one, and the file is published create-only.
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use maple_gpu_preview::film;
use maple_sidecar::SidecarStore;
use raw_core::{
    export::{encode_pixels, render_export_pixels_with_film, ExportFormat, ExportOptions},
    pipeline::{self, ExportDepth, RawInput},
    stages::imported_auto_wb,
    types::adjustment::AdjustmentModel,
    view::encode::TargetPrimaries,
};

use crate::{editor::canvas::Source, library::Photo};

/// The Mac's fit-size export when no canvas has measured one.
pub(crate) const FIT_EDGE: u32 = 2040;
pub(crate) const DEFAULT_QUALITY: u8 = 92;
const NAMES_TRIED: u32 = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    JpegSrgb,
    JpegP3,
    Tiff16,
    Png,
}

impl Format {
    pub(crate) const ALL: [Self; 4] = [Self::JpegSrgb, Self::JpegP3, Self::Tiff16, Self::Png];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::JpegSrgb => "JPEG (sRGB)",
            Self::JpegP3 => "JPEG (Display P3)",
            Self::Tiff16 => "TIFF 16-bit",
            Self::Png => "PNG",
        }
    }

    pub(crate) fn has_quality(self) -> bool {
        matches!(self, Self::JpegSrgb | Self::JpegP3)
    }

    fn container(self) -> ExportFormat {
        match self {
            Self::JpegSrgb | Self::JpegP3 => ExportFormat::Jpeg,
            Self::Tiff16 => ExportFormat::Tiff16,
            Self::Png => ExportFormat::Png,
        }
    }

    fn primaries(self) -> TargetPrimaries {
        match self {
            Self::JpegP3 => TargetPrimaries::P3,
            Self::JpegSrgb | Self::Tiff16 | Self::Png => TargetPrimaries::Srgb,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Size {
    Fit,
    Full,
}

impl Size {
    pub(crate) const ALL: [Self; 2] = [Self::Fit, Self::Full];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Fit => "2040 px",
            Self::Full => "Full Size",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Choices {
    pub format: Format,
    pub size: Size,
    pub quality: u8,
}

impl Choices {
    fn options(self) -> ExportOptions {
        ExportOptions {
            format: self.format.container(),
            quality: self.quality,
            target: self.format.primaries(),
            max_long_edge: (self.size == Size::Fit).then_some(FIT_EDGE),
        }
    }
}

/// The quality a field holds, when it is one the encoder takes.
pub(crate) fn quality(text: &str) -> Option<u8> {
    text.trim()
        .parse()
        .ok()
        .filter(|quality| (1..=100).contains(quality))
}

/// One photo to export. `model` is what the editor has on screen; a photo that is not
/// open exports with what its sidecar holds.
#[derive(Clone)]
pub(crate) struct Job {
    pub photo: Photo,
    pub model: Option<AdjustmentModel>,
}

fn saved(photo: &Photo) -> Result<AdjustmentModel, String> {
    let sidecar = photo
        .sidecar_target()
        .ok_or("This photo has no place for a sidecar")?;
    SidecarStore::open_sidecar(sidecar)
        .map(|(_, document)| document.model)
        .map_err(|error| error.to_string())
}

fn developed(
    source: &Source,
    model: &AdjustmentModel,
    choices: Choices,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, String> {
    let (model, film) = film::renderable(model)?;
    let lut = film.as_ref().map(|film| film.lut);
    let options = choices.options();
    let (width, height, pixels) = match &source.raw {
        Some(raw) => {
            let model = imported_auto_wb::resolve(raw, &model, raw_core::CancelToken::new(cancel))
                .map_err(|error| error.to_string())?;
            render_export_pixels_with_film(
                raw,
                &model,
                Some(RawInput::Bytes {
                    bytes: &source.bytes,
                    ext: &source.ext,
                }),
                &options,
                lut,
            )
        }
        None => pipeline::render_export_raster_cancellable(
            &source.bytes,
            &model,
            options.max_long_edge,
            options.target,
            match options.format {
                ExportFormat::Tiff16 => ExportDepth::Sixteen,
                _ => ExportDepth::Eight,
            },
            lut,
            raw_core::CancelToken::new(cancel),
        ),
    }
    .map_err(|error| error.to_string())?;
    encode_pixels(width, height, pixels, &options)
        .map(|image| image.bytes)
        .map_err(|error| error.to_string())
}

fn numbered(stem: &str, extension: &str, attempt: u32) -> String {
    match attempt {
        1 => format!("{stem}.{extension}"),
        later => format!("{stem}-{later}.{extension}"),
    }
}

/// Writes `bytes` under the first free name for `stem`, never over a file that is there,
/// and returns the name used.
fn published(bytes: &[u8], folder: &Path, stem: &str, extension: &str) -> Result<String, String> {
    let written = |error: std::io::Error| error.to_string();
    let mut file = tempfile::NamedTempFile::new_in(folder).map_err(written)?;
    file.write_all(bytes).map_err(written)?;
    file.as_file().sync_all().map_err(written)?;
    let mut attempt = 1;
    loop {
        let name = numbered(stem, extension, attempt);
        match file.persist_noclobber(folder.join(&name)) {
            Ok(_) => return Ok(name),
            Err(refused)
                if refused.error.kind() == std::io::ErrorKind::AlreadyExists
                    && attempt < NAMES_TRIED =>
            {
                file = refused.file;
                attempt += 1;
            }
            Err(refused) => return Err(refused.error.to_string()),
        }
    }
}

/// Develops one photo into `folder` and returns the new file. A cancel that arrives
/// while it develops leaves no file behind.
pub(crate) fn export(
    job: &Job,
    choices: Choices,
    folder: &Path,
    cancel: &AtomicBool,
) -> Result<PathBuf, String> {
    let model = match &job.model {
        Some(model) => model.clone(),
        None => saved(&job.photo)?,
    };
    let source = Source::open(&job.photo)?;
    let bytes = developed(&source, &model, choices, cancel)?;
    if cancel.load(Ordering::Acquire) {
        return Err("Cancelled".into());
    }
    let stem = job
        .photo
        .path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .filter(|stem| !stem.is_empty())
        .unwrap_or_else(|| "Photo".into());
    let extension = choices.format.container().extension();
    published(&bytes, folder, &stem, extension).map(|name| folder.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{media_kind, MediaKind};

    fn photo(path: PathBuf) -> Photo {
        Photo {
            name: path.file_name().unwrap().to_string_lossy().into_owned(),
            kind: media_kind(&path).unwrap(),
            path,
            modified_ns: 0,
            size: 0,
            sidecar: None,
        }
    }

    fn wide_png(folder: &Path) -> Photo {
        let path = folder.join("wide.png");
        image::RgbImage::from_fn(4000, 1000, |x, _| image::Rgb([(x % 255) as u8, 90, 160]))
            .save(&path)
            .unwrap();
        photo(path)
    }

    #[test]
    fn a_taken_name_gets_a_number_and_nothing_is_replaced() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("a.jpg"), b"first").unwrap();
        assert_eq!(
            published(b"second", folder.path(), "a", "jpg").unwrap(),
            "a-2.jpg"
        );
        assert_eq!(
            published(b"third", folder.path(), "a", "jpg").unwrap(),
            "a-3.jpg"
        );
        assert_eq!(
            std::fs::read(folder.path().join("a.jpg")).unwrap(),
            b"first"
        );
        assert_eq!(
            std::fs::read(folder.path().join("a-2.jpg")).unwrap(),
            b"second"
        );
        let left: Vec<_> = std::fs::read_dir(folder.path()).unwrap().collect();
        assert_eq!(left.len(), 3, "no temporary file stays behind");
    }

    #[test]
    fn a_raster_exports_at_the_fit_size_and_at_full_size() {
        let folder = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let job = Job {
            photo: wide_png(folder.path()),
            model: None,
        };
        assert_eq!(job.photo.kind, MediaKind::Raster);
        let cancel = AtomicBool::new(false);
        let sized = |format, size| {
            let choices = Choices {
                format,
                size,
                quality: DEFAULT_QUALITY,
            };
            let file = export(&job, choices, out.path(), &cancel).unwrap();
            (
                file.file_name().unwrap().to_string_lossy().into_owned(),
                image::image_dimensions(&file).unwrap(),
            )
        };
        assert_eq!(
            sized(Format::JpegSrgb, Size::Fit),
            ("wide.jpg".into(), (2040, 510))
        );
        assert_eq!(
            sized(Format::JpegP3, Size::Full),
            ("wide-2.jpg".into(), (4000, 1000))
        );
        assert_eq!(
            sized(Format::Png, Size::Fit),
            ("wide.png".into(), (2040, 510))
        );
        assert_eq!(
            sized(Format::Tiff16, Size::Fit),
            ("wide.tif".into(), (2040, 510))
        );
        assert!(
            !folder.path().join("wide.xmp").exists(),
            "an export writes no sidecar"
        );
    }

    #[test]
    fn a_cancelled_export_leaves_no_file() {
        let folder = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let job = Job {
            photo: wide_png(folder.path()),
            model: Some(AdjustmentModel::default()),
        };
        let choices = Choices {
            format: Format::Png,
            size: Size::Fit,
            quality: DEFAULT_QUALITY,
        };
        assert!(export(&job, choices, out.path(), &AtomicBool::new(true)).is_err());
        assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 0);
    }

    #[test]
    fn quality_is_a_whole_number_the_encoder_takes() {
        assert_eq!(quality(" 92 "), Some(92));
        assert_eq!(quality("0"), None);
        assert_eq!(quality("101"), None);
        assert_eq!(quality("high"), None);
    }
}
