//! A DNG whose IFD0 is a valid Bayer raw and whose SubIFD is an 8-bit RGB
//! preview (`NewSubFileType` 1) with caller-chosen declared dimensions — the
//! layout `rawler`'s `full_image` reads the embedded preview from.

use super::synth_dng::*;

const TAG_SUB_IFDS: u16 = 330;
const TAG_SAMPLE_FORMAT: u16 = 339;
const TAG_JPEG_INTERCHANGE_FORMAT: u16 = 513;
const TAG_JPEG_INTERCHANGE_FORMAT_LENGTH: u16 = 514;
const TAG_ROW_INTERLEAVE_FACTOR: u16 = 50975;
const TAG_COLUMN_INTERLEAVE_FACTOR: u16 = 52547;
const SAMPLE_FORMAT_INT: u16 = 2;
const PHOTOMETRIC_RGB: u16 = 2;
const PHOTOMETRIC_YCBCR: u16 = 6;
const PHOTOMETRIC_CFA: u16 = 32803;
const COMPRESSION_NONE: u16 = 1;
const COMPRESSION_JPEG: u16 = 7;
const TAG_TILE_WIDTH: u16 = 322;
const TAG_TILE_LENGTH: u16 = 323;
const TAG_TILE_OFFSETS: u16 = 324;
const TAG_TILE_BYTE_COUNTS: u16 = 325;
const SAMPLE_FORMAT_FLOAT: u16 = 3;
const IFD0_AT: u32 = 8;
const JPEG_SIDE: (u32, u32) = (8, 4);

#[derive(Clone, Copy)]
pub enum PreviewStrip {
    Uncompressed,
    /// A real 8x4 baseline JPEG strip, whatever dimensions the IFD declares.
    Jpeg,
    /// An uncompressed preview IFD declaring signed samples (`SampleFormat`
    /// 2); rawler's `plain_image_from_ifd` reaches an `unimplemented!` arm.
    SignedSamples,
}

/// How the preview IFD records where its JPEG sits.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StripLayout {
    /// One strip, offset and byte count stored as LONG.
    Long,
    /// One strip, offset and byte count stored as SHORT: what a writer emits
    /// for a preview under 64 KB.
    Short,
    /// One strip, plus tile tags that name the same bytes as a single tile.
    TiledWithStrayStrip,
    /// One LONG strip whose `RowsPerStrip` is zero.
    ZeroRowsPerStrip,
    /// Two strips, the first `first_len` bytes of the data and the second the rest.
    TwoStrips { first_len: u32 },
}

#[derive(Clone)]
pub struct SubIfd {
    pub new_subfile_type: u32,
    pub width: u32,
    pub height: u32,
    pub bits: u16,
    pub samples: u16,
    pub float: bool,
    pub signed: bool,
    pub compression: u16,
    pub photometric: u16,
    pub jpeg_interchange: Option<(u32, u32)>,
    pub row_interleave: Option<u32>,
    pub column_interleave: Option<u32>,
    pub layout: StripLayout,
    pub data: Vec<u8>,
}

impl SubIfd {
    pub fn rgb(width: u32, height: u32, bits: u16) -> Self {
        let bytes = (width as usize) * (height as usize) * 3 * usize::from(bits / 8);
        Self {
            data: vec![0x80; bytes],
            ..Self::declared(width, height, bits)
        }
    }

    /// The headers of an uncompressed RGB image, with no sample data behind them.
    pub fn declared(width: u32, height: u32, bits: u16) -> Self {
        Self {
            new_subfile_type: 1,
            width,
            height,
            bits,
            samples: 3,
            float: false,
            signed: false,
            compression: COMPRESSION_NONE,
            photometric: PHOTOMETRIC_RGB,
            jpeg_interchange: None,
            row_interleave: None,
            column_interleave: None,
            layout: StripLayout::Long,
            data: Vec::new(),
        }
    }

    pub fn float_rgb(width: u32, height: u32) -> Self {
        Self {
            float: true,
            bits: 32,
            ..Self::rgb(width, height, 32)
        }
    }

    pub fn jpeg_compressed(jpeg: &[u8], width: u32, height: u32) -> Self {
        Self {
            compression: COMPRESSION_JPEG,
            photometric: PHOTOMETRIC_YCBCR,
            data: jpeg.to_vec(),
            ..Self::declared(width, height, 8)
        }
    }

    pub fn cfa(width: u32, height: u32) -> Self {
        Self {
            samples: 1,
            photometric: PHOTOMETRIC_CFA,
            data: vec![0x80; (width as usize) * (height as usize) * 2],
            ..Self::rgb(width, height, 16)
        }
    }
}

pub fn dng_with_preview_sub_ifd(
    strip: PreviewStrip,
    declared_width: u32,
    declared_height: u32,
) -> Vec<u8> {
    let spec = match strip {
        PreviewStrip::Uncompressed => SubIfd::rgb(declared_width, declared_height, 8),
        PreviewStrip::SignedSamples => SubIfd {
            signed: true,
            ..SubIfd::rgb(declared_width, declared_height, 8)
        },
        PreviewStrip::Jpeg => {
            SubIfd::jpeg_compressed(&baseline_jpeg(), declared_width, declared_height)
        }
    };
    dng_with_sub_ifds(&[spec])
}

/// A DNG whose SubIFD preview is the caller's own baseline JPEG.
pub fn dng_with_jpeg_preview(jpeg: &[u8], width: u32, height: u32) -> Vec<u8> {
    dng_with_jpeg_preview_layout(jpeg, width, height, StripLayout::Long)
}

/// [`dng_with_jpeg_preview`] with the strip recorded the way `layout` says.
pub fn dng_with_jpeg_preview_layout(
    jpeg: &[u8],
    width: u32,
    height: u32,
    layout: StripLayout,
) -> Vec<u8> {
    dng_with_sub_ifds(&[SubIfd {
        layout,
        ..SubIfd::jpeg_compressed(jpeg, width, height)
    }])
}

pub fn dng_with_sub_ifds(images: &[SubIfd]) -> Vec<u8> {
    let grey = SyntheticGreyDng::default();
    let raw_len = grey.width * grey.height * 2;

    let ifd0 = |raw_at: u32, sub_ifds_at: &[u32]| {
        let mut ifd = grey.build_ifd0(raw_at);
        ifd.add_longs(TAG_SUB_IFDS, sub_ifds_at.to_vec());
        ifd
    };
    let sub_ifd = |image: &SubIfd, data_at: u32| {
        let mut ifd = Ifd::new();
        ifd.add_long(TAG_NEW_SUBFILE_TYPE, image.new_subfile_type);
        ifd.add_long(TAG_IMAGE_WIDTH, image.width);
        ifd.add_long(TAG_IMAGE_LENGTH, image.height);
        ifd.add_shorts(
            TAG_BITS_PER_SAMPLE,
            vec![image.bits; usize::from(image.samples)],
        );
        ifd.add_short(TAG_COMPRESSION, image.compression);
        ifd.add_short(TAG_PHOTOMETRIC, image.photometric);
        if let Some((offset, length)) = image.jpeg_interchange {
            ifd.add_long(TAG_JPEG_INTERCHANGE_FORMAT, offset);
            ifd.add_long(TAG_JPEG_INTERCHANGE_FORMAT_LENGTH, length);
        }
        if let Some(factor) = image.row_interleave {
            ifd.add_long(TAG_ROW_INTERLEAVE_FACTOR, factor);
        }
        if let Some(factor) = image.column_interleave {
            ifd.add_long(TAG_COLUMN_INTERLEAVE_FACTOR, factor);
        }
        let byte_count = image.data.len() as u32;
        match image.layout {
            StripLayout::Short => {
                ifd.add_short(TAG_STRIP_OFFSETS, data_at as u16);
                ifd.add_short(TAG_STRIP_BYTE_COUNTS, byte_count as u16);
            }
            StripLayout::TwoStrips { first_len } => {
                ifd.add_longs(TAG_STRIP_OFFSETS, vec![data_at, data_at + first_len]);
                ifd.add_longs(
                    TAG_STRIP_BYTE_COUNTS,
                    vec![first_len, byte_count - first_len],
                );
            }
            StripLayout::Long
            | StripLayout::TiledWithStrayStrip
            | StripLayout::ZeroRowsPerStrip => {
                ifd.add_long(TAG_STRIP_OFFSETS, data_at);
                ifd.add_long(TAG_STRIP_BYTE_COUNTS, byte_count);
            }
        }
        if image.layout == StripLayout::TiledWithStrayStrip {
            ifd.add_long(TAG_TILE_WIDTH, image.width);
            ifd.add_long(TAG_TILE_LENGTH, image.height);
            ifd.add_long(TAG_TILE_OFFSETS, data_at);
            ifd.add_long(TAG_TILE_BYTE_COUNTS, byte_count);
        }
        if image.signed {
            ifd.add_short(TAG_SAMPLE_FORMAT, SAMPLE_FORMAT_INT);
        } else if image.float {
            ifd.add_short(TAG_SAMPLE_FORMAT, SAMPLE_FORMAT_FLOAT);
        }
        ifd.add_short(TAG_SAMPLES_PER_PIXEL, image.samples);
        let rows_per_strip = match image.layout {
            StripLayout::ZeroRowsPerStrip => 0,
            StripLayout::TwoStrips { .. } => image.height / 2,
            _ => image.height,
        };
        ifd.add_long(TAG_ROWS_PER_STRIP, rows_per_strip);
        ifd
    };
    let serialised_len = |ifd: Ifd, at: u32| {
        let mut probe = Vec::new();
        ifd.serialise_into(&mut probe, at);
        probe.len() as u32
    };

    let raw_at = IFD0_AT + serialised_len(ifd0(0, &vec![0; images.len()]), IFD0_AT);
    let first_ifd_at = raw_at + raw_len;

    let mut ifd_at = Vec::with_capacity(images.len());
    let mut data_at = Vec::with_capacity(images.len());
    let mut cursor = first_ifd_at;
    for image in images {
        ifd_at.push(cursor);
        cursor += serialised_len(sub_ifd(image, 0), cursor);
        data_at.push(cursor);
        cursor += image.data.len() as u32;
    }

    let mut bytes = vec![0x49, 0x49, 0x2A, 0x00, 8, 0, 0, 0];
    ifd0(raw_at, &ifd_at).serialise_into(&mut bytes, IFD0_AT);
    bytes.extend_from_slice(&grey.build_strip());
    for (index, image) in images.iter().enumerate() {
        sub_ifd(image, data_at[index]).serialise_into(&mut bytes, ifd_at[index]);
        bytes.extend_from_slice(&image.data);
    }
    bytes
}

fn baseline_jpeg() -> Vec<u8> {
    let (width, height) = JPEG_SIDE;
    let rgb = vec![0x80; (width * height * 3) as usize];
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90)
        .encode(&rgb, width, height, image::ExtendedColorType::Rgb8)
        .expect("encoding a constant 8x4 JPEG cannot fail");
    out
}
