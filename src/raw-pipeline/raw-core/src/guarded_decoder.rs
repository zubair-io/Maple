//! Rawler's header reading for code that runs outside its own guard. `rawler::decode` turns a
//! decoder panic into an error, but `get_decoder` and `raw_metadata` let it through, and an
//! app reading a folder's headers must not end because one file is damaged or half supported.
use rawler::decoders::{Decoder, RawDecodeParams, RawMetadata};
use rawler::rawsource::RawSource;
use rawler::RawlerError;
use std::panic::{self, AssertUnwindSafe};

type Result<T> = std::result::Result<T, RawlerError>;

/// Runs `read`, turning a panic into the error `on_panic` makes.
pub(crate) fn catch<T, E>(
    read: impl FnOnce() -> std::result::Result<T, E>,
    on_panic: impl FnOnce() -> E,
) -> std::result::Result<T, E> {
    panic::catch_unwind(AssertUnwindSafe(read)).unwrap_or_else(|_| Err(on_panic()))
}

fn panicked() -> RawlerError {
    RawlerError::DecoderFailed("the decoder panicked while reading the headers".into())
}

pub(crate) fn open(source: &RawSource<'_>) -> Result<Box<dyn Decoder>> {
    catch(|| rawler::get_decoder(source), panicked)
}

pub(crate) fn metadata(decoder: &dyn Decoder, source: &RawSource<'_>) -> Result<RawMetadata> {
    catch(
        || decoder.raw_metadata(source, &RawDecodeParams::default()),
        panicked,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{api, raw_dimensions, view::auto_profile::preview};

    /// The smallest file rawler takes for a Sigma X3F: a header and an empty directory.
    fn empty_x3f() -> Vec<u8> {
        let mut file = b"FOVb".to_vec();
        file.extend(0x0002_0003_u32.to_le_bytes());
        file.extend([0; 32]);
        file.extend(b"SECd");
        file.extend(0x0002_0000_u32.to_le_bytes());
        file.extend(0_u32.to_le_bytes());
        file.extend(40_u32.to_le_bytes());
        file
    }

    #[test]
    fn a_panic_becomes_the_given_error() {
        let read = catch(
            || -> std::result::Result<(), &str> { panic!("odd file") },
            || "caught",
        );
        assert_eq!(read, Err("caught"));
    }

    #[test]
    fn an_x3f_reports_errors_instead_of_ending_the_app() {
        let file = empty_x3f();
        let source = RawSource::new_from_slice(&file);
        let decoder = rawler::get_decoder(&source).expect("rawler knows the signature");
        assert!(decoder
            .raw_metadata(&source, &RawDecodeParams::default())
            .is_err());
        assert!(api::read_exif(&file, "x3f").is_err());
        assert!(raw_dimensions::from_bytes(&file, "x3f").is_err());
        assert_eq!(
            preview::detect_jpeg_color_space_from_bytes(&file, "x3f"),
            preview::JpegColorSpace::SRgb
        );
    }

    #[test]
    fn a_file_cut_short_anywhere_never_panics() {
        let dng = include_bytes!("../../../../test-fixtures/android/portrait.dng").to_vec();
        for (file, extension) in [(empty_x3f(), "x3f"), (dng, "dng")] {
            for length in 0..file.len().min(2048) {
                let cut = &file[..length];
                let _ = api::read_exif(cut, extension);
                let _ = raw_dimensions::from_bytes(cut, extension);
                let _ = api::read_raster_exif_from(RawSource::new_from_slice(cut));
            }
        }
    }
}
