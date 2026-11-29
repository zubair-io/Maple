//! What an embedded-preview extraction will decode, read from the container's
//! headers alone (#6206).
//!
//! The server reserves memory for an extraction before it runs one, and the
//! peak follows the image the extraction decodes. [`probe_embedded_preview`]
//! asks the same decoder selection extraction uses (`rawler::get_decoder`, by
//! the file's Make and DNG tags rather than its extension), then applies that
//! decoder's own preview choice to the IFDs without decoding any pixels. It
//! reports the size of the one image extraction decodes and which decode path
//! runs, because the paths cost very differently per pixel.
//!
//! `None` means "cannot tell": a decoder whose preview choice is not mirrored
//! here, an image whose encoding the cost table has no measurement for, or a
//! header that cannot be read. The caller then reserves by file size instead.

use std::panic::AssertUnwindSafe;

use rawler::decoders::dng::preview_sub_ifd;
use rawler::decoders::FormatHint;
use rawler::formats::tiff::reader::TiffReader;
use rawler::formats::tiff::{GenericTiffReader, IFD};
use rawler::rawsource::RawSource;
use rawler::tags::{DngTag, ExifTag, TiffCommonTag};

use crate::jpeg_frame::{jpeg_frame, JpegFrame};

/// A frame header past this window is reported as unknown, not as empty.
const JPEG_HEADER_WINDOW_BYTES: u64 = 1024 * 1024;
const SOF_BASELINE: u8 = 0xC0;
const SOF_EXTENDED_SEQUENTIAL: u8 = 0xC1;
const REDUCED_RESOLUTION_IMAGE: u32 = 1;
const UNCOMPRESSED: u32 = 1;
const LOSSY_JPEG: u32 = 6;
const MODERN_JPEG: u32 = 7;
const PHOTOMETRIC_BLACK_IS_ZERO: u32 = 1;
const PHOTOMETRIC_YCBCR: u32 = 6;
const SAMPLE_FORMAT_UINT: u32 = 1;
const SAMPLE_FORMAT_FLOAT: u32 = 3;

/// How the image is decoded, which sets its cost per pixel. Declared from cheapest to costliest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u64)]
pub enum DecodePath {
    /// A camera JPEG decoded straight to 8-bit RGB.
    CameraJpeg = 1,
    /// rawler's general TIFF reader on uncompressed 8-bit samples.
    GeneralInt8 = 2,
    /// The general reader on a JPEG-compressed 8-bit image.
    GeneralJpeg = 3,
    /// The general reader on uncompressed 9 to 16-bit samples.
    GeneralInt16 = 4,
    /// The general reader on uncompressed float samples.
    GeneralFloat = 5,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreviewProbe {
    /// RGB-equivalent pixels of the image extraction decodes: samples divided by three.
    pub pixels: u64,
    pub path: DecodePath,
}

pub fn probe_embedded_preview(source: RawSource<'_>, ext: &str) -> Option<PreviewProbe> {
    let source = source.with_path(format!("rawfile.{ext}"));
    let probed = std::panic::catch_unwind(AssertUnwindSafe(|| probe(&source))).ok()?;
    match source.failure() {
        Some(_) => None,
        None => probed,
    }
}

fn probe(source: &RawSource<'_>) -> Option<PreviewProbe> {
    let decoder = rawler::get_decoder(source).ok()?;
    let hint = decoder.format_hint();
    let tiff = GenericTiffReader::new(&mut source.reader(), 0, 0, None, &[]).ok()?;
    preview_of(hint, &tiff, source)
}

/// The preview each decoder's `full_image` (then `thumbnail_image`) hands extraction, which tries
/// no other slot for a TIFF container. Decoders not listed keep their preview elsewhere (a maker
/// note, a tag payload, a box) and are not mirrored.
pub(crate) fn preview_of(
    hint: FormatHint,
    tiff: &GenericTiffReader,
    source: &RawSource<'_>,
) -> Option<PreviewProbe> {
    let root = tiff.root_ifd();
    match hint {
        FormatHint::DNG => dng_preview(root, source),
        FormatHint::ARW => jpeg_at_interchange(root, source),
        FormatHint::NEF => nef_preview(tiff, source),
        FormatHint::CR2 | FormatHint::TFR => root_strip_preview(root, source),
        _ => None,
    }
}

fn tag(ifd: &IFD, t: TiffCommonTag) -> Option<u32> {
    ifd.get_entry(t).map(|entry| entry.force_u32(0))
}

/// Compared as the 32-bit value `dng.rs` reads: rawler's 16-bit accessor panics on the larger
/// values some cameras write.
fn is_reduced(ifd: &IFD) -> bool {
    tag(ifd, TiffCommonTag::NewSubFileType) == Some(REDUCED_RESOLUTION_IMAGE)
}

/// `full_image` takes the SubIFD [`preview_sub_ifd`] picks; with none, `thumbnail_image` takes the
/// root IFD when it is reduced-resolution. When both exist, a failed first decode falls through to
/// the second, so the answer holds only if the root image is no larger and no costlier than the
/// SubIFD one.
fn dng_preview(root: &IFD, source: &RawSource<'_>) -> Option<PreviewProbe> {
    let sub_ifd = root
        .get_sub_ifd_all(TiffCommonTag::SubIFDs)
        .and_then(|ifds| preview_sub_ifd(ifds));
    match (sub_ifd, is_reduced(root)) {
        (Some(ifd), false) => general_image(ifd, source),
        (None, true) => general_image(root, source),
        (Some(ifd), true) => {
            let first = general_image(ifd, source)?;
            let fallback = general_image(root, source)?;
            (fallback.pixels <= first.pixels && fallback.path <= first.path).then_some(first)
        }
        (None, false) => None,
    }
}

/// The `SOFn` marker of a JPEG stream, read by walking its segments up to the frame header.
fn sof_marker(stream: &[u8]) -> Option<u8> {
    if stream.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut at = 2;
    loop {
        if *stream.get(at)? != 0xFF {
            return None;
        }
        let marker = *stream.get(at + 1)?;
        match marker {
            0xFF => at += 1,
            0x01 | 0xD0..=0xD8 => at += 2,
            0xD9 | 0xDA => return None,
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => return Some(marker),
            _ => {
                let length = u16::from_be_bytes([*stream.get(at + 2)?, *stream.get(at + 3)?]);
                at += 2 + usize::from(length);
            }
        }
    }
}

/// The frame of a baseline or extended-sequential JPEG. A progressive stream decodes through
/// coefficient buffers the per-pixel costs were not measured with, so it is not sized.
fn sequential_frame(source: &RawSource<'_>, offset: u64, length: u64) -> Option<JpegFrame> {
    let header = source
        .subview(offset, length.min(JPEG_HEADER_WINDOW_BYTES))
        .ok()?;
    matches!(sof_marker(header)?, SOF_BASELINE | SOF_EXTENDED_SEQUENTIAL)
        .then(|| jpeg_frame(header))
        .flatten()
}

fn interleaved(ifd: &IFD) -> bool {
    [DngTag::RowInterleaveFactor, DngTag::ColumnInterleaveFactor]
        .into_iter()
        .any(|factor| ifd.get_entry(factor).is_some_and(|e| e.force_u32(0) != 1))
}

/// rawler's `dynamic_image_from_ifd`: the image's own strips or tiles, widened to 16-bit samples
/// by the TIFF reader, whatever JPEG-interchange tags the IFD also carries. A JPEG-compressed one
/// is sized by the larger of its tags and its strip's own frame header, which is what the
/// decompressor allocates by; with several strips or tiles each has its own frame, so it is not
/// sized.
fn general_image(ifd: &IFD, source: &RawSource<'_>) -> Option<PreviewProbe> {
    let samples = tag(ifd, TiffCommonTag::SamplesPerPixel)?;
    let bits = tag(ifd, TiffCommonTag::BitsPerSample)?;
    let compression = tag(ifd, TiffCommonTag::Compression).unwrap_or(UNCOMPRESSED);
    let photometric = tag(ifd, TiffCommonTag::PhotometricInt);
    let float = match tag(ifd, TiffCommonTag::SampleFormat) {
        None | Some(SAMPLE_FORMAT_UINT) => false,
        Some(SAMPLE_FORMAT_FLOAT) => true,
        Some(_) => return None,
    };
    if interleaved(ifd) {
        return None;
    }
    let path = match (float, compression, bits) {
        (true, UNCOMPRESSED, 32) => DecodePath::GeneralFloat,
        (false, UNCOMPRESSED, 8) => DecodePath::GeneralInt8,
        (false, UNCOMPRESSED, 9..=16) => DecodePath::GeneralInt16,
        (false, LOSSY_JPEG, 8) => DecodePath::GeneralJpeg,
        (false, MODERN_JPEG, 8)
            if matches!(
                photometric,
                Some(PHOTOMETRIC_YCBCR | PHOTOMETRIC_BLACK_IS_ZERO)
            ) =>
        {
            DecodePath::GeneralJpeg
        }
        _ => return None,
    };
    if !(matches!(samples, 1 | 3) && (samples == 3 || !float)) {
        return None;
    }
    let width = u64::from(tag(ifd, TiffCommonTag::ImageWidth)?);
    let height = u64::from(tag(ifd, TiffCommonTag::ImageLength)?);
    let tiles = (!ifd.has_entry(TiffCommonTag::StripOffsets)).then(|| {
        (
            tag(ifd, TiffCommonTag::TileWidth),
            tag(ifd, TiffCommonTag::TileLength),
        )
    });
    let (width, height) = match tiles {
        Some((Some(tile_w), Some(tile_h))) if tile_w > 0 && tile_h > 0 => (
            width
                .div_ceil(u64::from(tile_w))
                .checked_mul(u64::from(tile_w))?,
            height
                .div_ceil(u64::from(tile_h))
                .checked_mul(u64::from(tile_h))?,
        ),
        _ => (width, height),
    };
    let tagged = width
        .checked_mul(height)?
        .checked_mul(u64::from(samples))?
        .div_ceil(3);
    let pixels = match path {
        DecodePath::GeneralJpeg => tagged.max(first_strip_frame(ifd, source)?.area()),
        _ => tagged,
    };
    Some(PreviewProbe { pixels, path })
}

fn first_strip_frame(ifd: &IFD, source: &RawSource<'_>) -> Option<JpegFrame> {
    let (offsets, counts) = if ifd.has_entry(TiffCommonTag::StripOffsets) {
        (TiffCommonTag::StripOffsets, TiffCommonTag::StripByteCounts)
    } else {
        (TiffCommonTag::TileOffsets, TiffCommonTag::TileByteCounts)
    };
    if ifd.get_entry(offsets)?.count() != 1 {
        return None;
    }
    let offset = u64::from(ifd.base) + u64::from(tag(ifd, offsets)?);
    sequential_frame(source, offset, u64::from(tag(ifd, counts)?))
}

fn camera_jpeg(source: &RawSource<'_>, offset: u64, length: u64) -> Option<PreviewProbe> {
    sequential_frame(source, offset, length).map(|frame| PreviewProbe {
        pixels: frame.area(),
        path: DecodePath::CameraJpeg,
    })
}

fn jpeg_at_interchange(ifd: &IFD, source: &RawSource<'_>) -> Option<PreviewProbe> {
    let offset = ifd.get_entry(ExifTag::JPEGInterchangeFormat)?.force_u64(0);
    let length = ifd
        .get_entry(ExifTag::JPEGInterchangeFormatLength)?
        .force_u64(0);
    camera_jpeg(source, offset, length)
}

/// The reduced-resolution IFD with the longest JPEG stream (the last of equals); with none, the
/// root IFD through the general reader.
fn nef_preview(tiff: &GenericTiffReader, source: &RawSource<'_>) -> Option<PreviewProbe> {
    let longest = tiff
        .find_ifds_with_filter(|ifd| {
            is_reduced(ifd)
                && ifd
                    .get_entry(ExifTag::JPEGInterchangeFormatLength)
                    .is_some()
        })
        .into_iter()
        .max_by_key(|ifd| {
            ifd.get_entry(ExifTag::JPEGInterchangeFormatLength)
                .map(|length| length.force_u32(0))
        });
    match longest {
        Some(ifd) => jpeg_at_interchange(ifd, source),
        None => general_image(tiff.root_ifd(), source),
    }
}

/// CR2 and Hasselblad keep a full-resolution image in the root IFD's single strip: uncompressed
/// RGB, or a JPEG.
fn root_strip_preview(root: &IFD, source: &RawSource<'_>) -> Option<PreviewProbe> {
    if !root.contains_singlestrip_image() {
        return None;
    }
    if tag(root, TiffCommonTag::Compression).unwrap_or(UNCOMPRESSED) == UNCOMPRESSED {
        let width = u64::from(tag(root, TiffCommonTag::ImageWidth)?);
        let height = u64::from(tag(root, TiffCommonTag::ImageLength)?);
        return Some(PreviewProbe {
            pixels: width.checked_mul(height)?,
            path: DecodePath::GeneralInt8,
        });
    }
    let offset = u64::from(root.base) + u64::from(tag(root, TiffCommonTag::StripOffsets)?);
    camera_jpeg(
        source,
        offset,
        u64::from(tag(root, TiffCommonTag::StripByteCounts)?),
    )
}

#[cfg(test)]
#[path = "preview_probe_tests.rs"]
mod tests;
