use super::*;
use crate::test_support::synth_dng::*;
use crate::test_support::synth_dng_preview::{dng_with_sub_ifds, SubIfd};
use crate::test_support::synth_jpeg::jpeg;
use image::GenericImageView;

const TAG_JPEG_INTERCHANGE_FORMAT: u16 = 513;
const TAG_JPEG_INTERCHANGE_FORMAT_LENGTH: u16 = 514;
const PHOTOMETRIC_RGB: u16 = 2;
const COMPRESSION_OLD_JPEG: u16 = 6;
const COMPRESSION_DEFLATE: u16 = 8;

fn probe_bytes(bytes: &[u8], ext: &str) -> Option<PreviewProbe> {
    probe_embedded_preview(RawSource::new_from_borrowed_slice(bytes), ext)
}

fn probe_dng(images: &[SubIfd]) -> Option<PreviewProbe> {
    probe_bytes(&dng_with_sub_ifds(images), "dng")
}

fn found(pixels: u64, path: DecodePath) -> Option<PreviewProbe> {
    Some(PreviewProbe { pixels, path })
}

fn tiff_with_root(build: impl Fn(u32) -> Ifd, data: &[u8]) -> Vec<u8> {
    let mut sizing = Vec::new();
    build(0).serialise_into(&mut sizing, 8);
    let data_at = 8 + sizing.len() as u32;
    let mut bytes = vec![0x49, 0x49, 0x2A, 0x00, 8, 0, 0, 0];
    build(data_at).serialise_into(&mut bytes, 8);
    bytes.extend_from_slice(data);
    bytes
}

fn preview_of_tiff(hint: FormatHint, bytes: &[u8]) -> Option<PreviewProbe> {
    let source = RawSource::new_from_borrowed_slice(bytes).with_path("rawfile.tif");
    let tiff = GenericTiffReader::new(&mut source.reader(), 0, 0, None, &[]).unwrap();
    preview_of(hint, &tiff, &source)
}

fn jpeg_root(jpeg_bytes: &[u8]) -> Vec<u8> {
    let length = jpeg_bytes.len() as u32;
    tiff_with_root(
        |data_at| {
            let mut ifd = Ifd::new();
            ifd.add_long(TAG_JPEG_INTERCHANGE_FORMAT, data_at);
            ifd.add_long(TAG_JPEG_INTERCHANGE_FORMAT_LENGTH, length);
            ifd
        },
        jpeg_bytes,
    )
}

fn strip_root(compression: u16, width: u32, height: u32, data: &[u8]) -> Vec<u8> {
    let length = data.len() as u32;
    tiff_with_root(
        |data_at| {
            let mut ifd = Ifd::new();
            ifd.add_long(TAG_IMAGE_WIDTH, width);
            ifd.add_long(TAG_IMAGE_LENGTH, height);
            ifd.add_shorts(TAG_BITS_PER_SAMPLE, vec![8, 8, 8]);
            ifd.add_short(TAG_COMPRESSION, compression);
            ifd.add_short(TAG_PHOTOMETRIC, PHOTOMETRIC_RGB);
            ifd.add_long(TAG_STRIP_OFFSETS, data_at);
            ifd.add_short(TAG_SAMPLES_PER_PIXEL, 3);
            ifd.add_long(TAG_STRIP_BYTE_COUNTS, length);
            ifd
        },
        data,
    )
}

#[test]
fn a_dng_preview_image_is_costed_by_the_path_its_encoding_takes() {
    assert_eq!(
        probe_dng(&[SubIfd::rgb(400, 300, 8)]),
        found(120_000, DecodePath::GeneralInt8)
    );
    assert_eq!(
        probe_dng(&[SubIfd::rgb(400, 300, 16)]),
        found(120_000, DecodePath::GeneralInt16)
    );
    assert_eq!(
        probe_dng(&[SubIfd::float_rgb(400, 300)]),
        found(120_000, DecodePath::GeneralFloat)
    );
    let compressed = SubIfd::jpeg_compressed(&jpeg(64, 48, true, 1), 400, 300);
    assert_eq!(
        probe_dng(&[compressed]),
        found(120_000, DecodePath::GeneralJpeg)
    );
}

#[test]
fn a_huge_declared_size_is_reported_without_decoding_anything() {
    assert_eq!(
        probe_dng(&[SubIfd::declared(11_648, 8_736, 8)]),
        found(11_648 * 8_736, DecodePath::GeneralInt8)
    );
}

#[test]
fn a_raw_sensor_encoded_reduced_image_is_costed_at_its_true_size() {
    assert_eq!(
        probe_dng(&[SubIfd::cfa(3000, 2000)]),
        found(2_000_000, DecodePath::GeneralInt16)
    );
}

#[test]
fn jpeg_interchange_tags_on_a_dng_image_do_not_make_it_a_cheap_jpeg() {
    let tagged = SubIfd {
        jpeg_interchange: Some((0, 100)),
        ..SubIfd::rgb(400, 300, 8)
    };
    assert_eq!(
        probe_dng(&[tagged]),
        found(120_000, DecodePath::GeneralInt8)
    );
}

#[test]
fn a_larger_uncompressed_image_does_not_displace_the_first_reduced_image() {
    let small = SubIfd::rgb(100, 100, 8);
    let large = SubIfd::rgb(4000, 3000, 8);
    assert_eq!(
        probe_dng(&[small.clone(), large.clone()]),
        found(10_000, DecodePath::GeneralInt8)
    );
    assert_eq!(
        probe_dng(&[large, small]),
        found(12_000_000, DecodePath::GeneralInt8)
    );
}

#[test]
fn a_larger_jpeg_image_after_the_first_is_the_one_probed() {
    let small = SubIfd::jpeg_compressed(&jpeg(64, 48, true, 1), 64, 48);
    let large = SubIfd::jpeg_compressed(&jpeg(320, 240, true, 2), 320, 240);
    assert_eq!(
        probe_dng(&[small.clone(), large.clone()]),
        found(76_800, DecodePath::GeneralJpeg)
    );
    assert_eq!(
        probe_dng(&[SubIfd::rgb(100, 100, 8), large]),
        found(76_800, DecodePath::GeneralJpeg)
    );
}

#[test]
fn a_later_jpeg_the_decoder_cannot_take_leaves_the_first_probed() {
    let first = SubIfd::jpeg_compressed(&jpeg(64, 48, true, 1), 64, 48);
    let oversized = SubIfd::jpeg_compressed(&jpeg(64, 48, true, 2), 16_667, 8);
    let lossy = SubIfd {
        compression: 34892,
        ..SubIfd::jpeg_compressed(&jpeg(320, 240, true, 3), 320, 240)
    };
    for later in [oversized, lossy] {
        assert_eq!(
            probe_dng(&[first.clone(), later]),
            found(3_072, DecodePath::GeneralJpeg)
        );
    }
}

#[test]
fn an_old_style_jpeg_image_cannot_be_told() {
    let old_style = SubIfd {
        compression: COMPRESSION_OLD_JPEG,
        ..SubIfd::jpeg_compressed(&jpeg(64, 48, true, 1), 64, 48)
    };
    assert_eq!(probe_dng(&[old_style]), None);
}

#[test]
fn an_encoding_with_no_measured_cost_cannot_be_told() {
    let deflated = SubIfd {
        compression: COMPRESSION_DEFLATE,
        ..SubIfd::rgb(400, 300, 8)
    };
    assert_eq!(probe_dng(&[deflated]), None);
    let signed = SubIfd {
        signed: true,
        ..SubIfd::rgb(400, 300, 8)
    };
    assert_eq!(probe_dng(&[signed]), None);
    let four_samples = SubIfd {
        samples: 4,
        ..SubIfd::rgb(400, 300, 8)
    };
    assert_eq!(probe_dng(&[four_samples]), None);
}

fn reduced_ifd(width: u32, height: u32, float: bool) -> Ifd {
    let mut ifd = Ifd::new();
    ifd.add_long(TAG_NEW_SUBFILE_TYPE, 1);
    ifd.add_long(TAG_IMAGE_WIDTH, width);
    ifd.add_long(TAG_IMAGE_LENGTH, height);
    let bits = if float { 32 } else { 8 };
    ifd.add_shorts(TAG_BITS_PER_SAMPLE, vec![bits; 3]);
    ifd.add_short(TAG_COMPRESSION, 1);
    ifd.add_short(TAG_PHOTOMETRIC, PHOTOMETRIC_RGB);
    ifd.add_long(TAG_STRIP_OFFSETS, 0);
    ifd.add_short(TAG_SAMPLES_PER_PIXEL, 3);
    ifd.add_long(TAG_STRIP_BYTE_COUNTS, 0);
    if float {
        ifd.add_short(339, 3);
    }
    ifd
}

fn preview_of_root_and_sub(root: (u32, u32, bool), sub: (u32, u32)) -> Option<PreviewProbe> {
    const TAG_SUB_IFDS: u16 = 330;
    let build_root = |sub_at: u32| {
        let mut ifd = reduced_ifd(root.0, root.1, root.2);
        ifd.add_long(TAG_SUB_IFDS, sub_at);
        ifd
    };
    let mut sizing = Vec::new();
    build_root(0).serialise_into(&mut sizing, 8);
    let sub_at = 8 + sizing.len() as u32;
    let mut bytes = vec![0x49, 0x49, 0x2A, 0x00, 8, 0, 0, 0];
    build_root(sub_at).serialise_into(&mut bytes, 8);
    reduced_ifd(sub.0, sub.1, false).serialise_into(&mut bytes, sub_at);
    preview_of(FormatHint::DNG, &parsed(&bytes), &source_of(&bytes))
}

fn source_of(bytes: &[u8]) -> RawSource<'_> {
    RawSource::new_from_borrowed_slice(bytes).with_path("rawfile.dng")
}

fn parsed(bytes: &[u8]) -> GenericTiffReader {
    GenericTiffReader::new(&mut source_of(bytes).reader(), 0, 0, None, &[]).unwrap()
}

#[test]
fn a_root_thumbnail_beside_a_sub_ifd_preview_counts_only_when_it_is_no_costlier() {
    assert_eq!(
        preview_of_root_and_sub((256, 171, false), (1024, 683)),
        found(699_392, DecodePath::GeneralInt8)
    );
    assert_eq!(
        preview_of_root_and_sub((4000, 3000, false), (1024, 683)),
        None
    );
    assert_eq!(preview_of_root_and_sub((256, 171, true), (1024, 683)), None);
}

fn progressive(stream: &[u8]) -> Vec<u8> {
    let sof = stream
        .windows(2)
        .position(|pair| pair == [0xFF, 0xC0])
        .expect("a baseline frame header");
    let mut patched = stream.to_vec();
    patched[sof + 1] = 0xC2;
    patched
}

#[test]
fn a_jpeg_compressed_image_is_sized_by_the_larger_of_its_tags_and_its_own_frame() {
    let stream = jpeg(800, 600, true, 7);
    assert_eq!(
        probe_dng(&[SubIfd::jpeg_compressed(&stream, 100, 100)]),
        found(480_000, DecodePath::GeneralJpeg)
    );
    assert_eq!(
        probe_dng(&[SubIfd::jpeg_compressed(&stream, 2000, 1000)]),
        found(2_000_000, DecodePath::GeneralJpeg)
    );
}

#[test]
fn every_strip_layout_extraction_decodes_is_sized() {
    use crate::test_support::synth_dng_preview::StripLayout;
    let stream = jpeg(96, 64, true, 9);
    let expected = found(96 * 64, DecodePath::GeneralJpeg);
    for layout in [
        StripLayout::Long,
        StripLayout::Short,
        StripLayout::TiledWithStrayStrip,
    ] {
        let image = SubIfd {
            layout,
            ..SubIfd::jpeg_compressed(&stream, 96, 64)
        };
        assert_eq!(probe_dng(&[image]), expected);
    }
}

#[test]
fn a_jpeg_compressed_image_in_several_strips_cannot_be_told() {
    use crate::test_support::synth_dng_preview::StripLayout;
    let small = jpeg(16, 16, true, 10);
    let huge = jpeg(2000, 1500, true, 11);
    let first_len = small.len() as u32;
    let image = SubIfd {
        layout: StripLayout::TwoStrips { first_len },
        ..SubIfd::jpeg_compressed(&[small, huge].concat(), 16, 3016)
    };
    assert_eq!(probe_dng(&[image]), None);
}

#[test]
fn a_jpeg_compressed_image_with_an_unreadable_stream_cannot_be_told() {
    assert_eq!(
        probe_dng(&[SubIfd::jpeg_compressed(b"not a jpeg", 400, 300)]),
        None
    );
}

#[test]
fn a_progressive_jpeg_cannot_be_told_on_any_path() {
    let stream = progressive(&jpeg(64, 48, true, 8));
    assert_eq!(
        probe_dng(&[SubIfd::jpeg_compressed(&stream, 400, 300)]),
        None
    );
    assert_eq!(preview_of_tiff(FormatHint::ARW, &jpeg_root(&stream)), None);
    assert_eq!(
        preview_of_tiff(
            FormatHint::CR2,
            &strip_root(COMPRESSION_OLD_JPEG, 64, 48, &stream)
        ),
        None
    );
    let baseline = jpeg(64, 48, true, 8);
    assert_eq!(
        preview_of_tiff(FormatHint::ARW, &jpeg_root(&baseline)),
        found(64 * 48, DecodePath::CameraJpeg)
    );
}

#[test]
fn an_interleaved_image_cannot_be_told() {
    let rows = SubIfd {
        row_interleave: Some(2),
        ..SubIfd::rgb(400, 300, 8)
    };
    let columns = SubIfd {
        column_interleave: Some(2),
        ..SubIfd::rgb(400, 300, 8)
    };
    let plain = SubIfd {
        row_interleave: Some(1),
        column_interleave: Some(1),
        ..SubIfd::rgb(400, 300, 8)
    };
    assert_eq!(probe_dng(&[rows]), None);
    assert_eq!(probe_dng(&[columns]), None);
    assert_eq!(probe_dng(&[plain]), found(120_000, DecodePath::GeneralInt8));
}

#[test]
fn a_size_that_overflows_cannot_be_told() {
    assert_eq!(probe_dng(&[SubIfd::declared(u32::MAX, u32::MAX, 8)]), None);
    assert_eq!(
        preview_of_tiff(FormatHint::CR2, &strip_root(1, u32::MAX, u32::MAX, &[0; 8])),
        found(
            u64::from(u32::MAX) * u64::from(u32::MAX),
            DecodePath::GeneralInt8
        )
    );
}

#[test]
fn a_dng_with_no_reduced_image_cannot_be_told() {
    let sensor = SubIfd {
        new_subfile_type: 0,
        ..SubIfd::cfa(3000, 2000)
    };
    assert_eq!(probe_dng(&[sensor]), None);
}

#[test]
fn the_decoder_chosen_by_the_headers_decides_not_the_file_name() {
    let bytes = dng_with_sub_ifds(&[SubIfd::rgb(400, 300, 8)]);
    let expected = found(120_000, DecodePath::GeneralInt8);
    for ext in ["dng", "nef", "cr2", "arw", "jpg", "pef"] {
        assert_eq!(probe_bytes(&bytes, ext), expected, "{ext}");
    }
}

#[test]
fn a_decoder_whose_preview_choice_is_not_mirrored_cannot_be_told() {
    let bytes = dng_with_sub_ifds(&[SubIfd::rgb(400, 300, 8)]);
    let source = RawSource::new_from_borrowed_slice(&bytes);
    let tiff = GenericTiffReader::new(&mut source.reader(), 0, 0, None, &[]).unwrap();
    for hint in [
        FormatHint::PEF,
        FormatHint::ORF,
        FormatHint::RW2,
        FormatHint::IIQ,
    ] {
        assert_eq!(preview_of(hint, &tiff, &source), None, "{hint:?}");
    }
}

#[test]
fn garbage_and_non_tiff_input_cannot_be_told() {
    assert_eq!(probe_bytes(b"not a raw file", "dng"), None);
    assert_eq!(probe_bytes(&[], "dng"), None);
}

#[test]
fn a_camera_jpeg_is_sized_from_its_frame_header() {
    let bytes = jpeg_root(&jpeg(321, 123, true, 1));
    assert_eq!(
        preview_of_tiff(FormatHint::ARW, &bytes),
        found(321 * 123, DecodePath::CameraJpeg)
    );
}

#[test]
fn a_jpeg_whose_header_cannot_be_read_cannot_be_told() {
    assert_eq!(
        preview_of_tiff(FormatHint::ARW, &jpeg_root(b"not a jpeg stream")),
        None
    );
    assert_eq!(preview_of_tiff(FormatHint::ARW, &jpeg_root(&[])), None);
}

#[test]
fn a_jpeg_header_past_the_read_window_cannot_be_told_even_though_it_decodes() {
    let real = jpeg(64, 48, true, 2);
    let padding_segment = [&[0xFF, 0xE1, 0xFF, 0xFF][..], &vec![0u8; 0xFFFF - 2]].concat();
    let padded = [&real[..2], &padding_segment.repeat(20), &real[2..]].concat();
    assert!(padded.len() as u64 > JPEG_HEADER_WINDOW_BYTES);
    let decoded = image::load_from_memory_with_format(&padded, image::ImageFormat::Jpeg).unwrap();
    assert_eq!(decoded.dimensions(), (64, 48));
    assert_eq!(preview_of_tiff(FormatHint::ARW, &jpeg_root(&padded)), None);
}

#[test]
fn a_root_strip_is_an_uncompressed_image_or_a_jpeg() {
    let pixels = vec![0u8; 40 * 30 * 3];
    assert_eq!(
        preview_of_tiff(FormatHint::CR2, &strip_root(1, 40, 30, &pixels)),
        found(1200, DecodePath::GeneralInt8)
    );
    let stream = jpeg(80, 60, true, 3);
    assert_eq!(
        preview_of_tiff(
            FormatHint::TFR,
            &strip_root(COMPRESSION_OLD_JPEG, 80, 60, &stream)
        ),
        found(4800, DecodePath::CameraJpeg)
    );
    assert_eq!(
        preview_of_tiff(
            FormatHint::CR2,
            &strip_root(COMPRESSION_OLD_JPEG, 80, 60, b"lossless sensor data")
        ),
        None
    );
}

#[test]
fn nef_takes_the_longest_reduced_jpeg_and_otherwise_the_root_image() {
    let stream = jpeg(200, 100, true, 4);
    let length = stream.len() as u32;
    let reduced_jpeg_root = tiff_with_root(
        |data_at| {
            let mut ifd = Ifd::new();
            ifd.add_long(TAG_NEW_SUBFILE_TYPE, 1);
            ifd.add_long(TAG_JPEG_INTERCHANGE_FORMAT, data_at);
            ifd.add_long(TAG_JPEG_INTERCHANGE_FORMAT_LENGTH, length);
            ifd
        },
        &stream,
    );
    assert_eq!(
        preview_of_tiff(FormatHint::NEF, &reduced_jpeg_root),
        found(200 * 100, DecodePath::CameraJpeg)
    );
    let general_root = tiff_with_root(
        |data_at| {
            let mut ifd = Ifd::new();
            ifd.add_long(TAG_IMAGE_WIDTH, 50);
            ifd.add_long(TAG_IMAGE_LENGTH, 40);
            ifd.add_shorts(TAG_BITS_PER_SAMPLE, vec![8, 8, 8]);
            ifd.add_short(TAG_COMPRESSION, 1);
            ifd.add_short(TAG_PHOTOMETRIC, PHOTOMETRIC_RGB);
            ifd.add_long(TAG_STRIP_OFFSETS, data_at);
            ifd.add_short(TAG_SAMPLES_PER_PIXEL, 3);
            ifd.add_long(TAG_STRIP_BYTE_COUNTS, 0);
            ifd
        },
        &[],
    );
    assert_eq!(
        preview_of_tiff(FormatHint::NEF, &general_root),
        found(2000, DecodePath::GeneralInt8)
    );
}

/// The probe must never report less than the image the extraction decodes: the server reserves
/// memory from it. Fixture-gated, like the other tests over real RAWs.
#[test]
#[cfg_attr(not(feature = "fixtures"), ignore)]
fn fixture_probe_bounds_the_preview_each_extraction_decodes() {
    let probed = crate::test_support::fixtures::raw_files()
        .into_iter()
        .filter_map(|path| {
            let ext = path.extension()?.to_str()?.to_ascii_lowercase();
            let bytes = std::fs::read(&path).ok()?;
            let probe = probe_bytes(&bytes, &ext)?;
            let (image, _) = crate::preview::extract_embedded_preview(&bytes, &ext).ok()?;
            let (width, height) = image.dimensions();
            let decoded = u64::from(width) * u64::from(height);
            let name = path.file_name()?.to_str()?.to_owned();
            assert!(
                probe.pixels >= decoded,
                "{name}: the probe reports {} px, the extraction decodes {decoded}",
                probe.pixels
            );
            if let Some((_, expected)) = FIXTURE_PATHS.iter().find(|(file, _)| *file == name) {
                assert_eq!(probe.path, *expected, "{name}");
            }
            Some(())
        })
        .count();
    assert!(probed >= 10, "only {probed} fixtures were probed");
}

/// The decode path each fixture's preview takes, from its IFDs.
const FIXTURE_PATHS: &[(&str, DecodePath)] = &[
    ("084A0440.CR2", DecodePath::CameraJpeg),
    ("test_0003.CR2", DecodePath::CameraJpeg),
    ("test_0009.CR2", DecodePath::CameraJpeg),
    ("test_0011.ARW", DecodePath::CameraJpeg),
    ("test_0014.NEF", DecodePath::CameraJpeg),
    ("test_0004.fff", DecodePath::GeneralInt8),
    ("test_0002.dng", DecodePath::GeneralInt8),
    ("test_0000.DNG", DecodePath::GeneralJpeg),
    ("test_0006.DNG", DecodePath::GeneralJpeg),
    ("test_0013.DNG", DecodePath::GeneralJpeg),
    ("test_0015.dng", DecodePath::GeneralJpeg),
    ("test_0017.dng", DecodePath::GeneralJpeg),
];
