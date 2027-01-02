//! Portable, scene-referred Rust raw-core per `docs/spec/`.
//!
//! Slice 1 scope: decode → bilinear demosaic → minimal DCP →
//! white balance → exposure → dehaze → AgX → Rec.2020→sRGB → PNG.

#![warn(clippy::all, rust_2018_idioms)]

pub mod error;
pub use error::{Error, Result};

pub mod cancel;
pub use cancel::CancelToken;

pub mod math;

pub mod camera_calibration;

pub mod color;
pub mod color_labels;

pub mod image;
pub use image::{CfaPattern, ColorSpace, ExifOrientation, Image, RawImage};

pub mod black_level;
pub mod decode;
pub(crate) mod masked_margin;
pub mod raw_dimensions;

pub mod lens_profile;

pub mod decode_cache;

pub mod dng_ifd_walker;

pub mod linearize;
pub mod sensor_gain_maps;

pub mod demosaic;

pub mod stages;

pub mod view;

pub mod synthetic_input;

pub mod png;

pub mod jpeg;

#[cfg(feature = "avif-encode")]
pub mod avif;

#[cfg(feature = "avif")]
pub mod avif_decode;
#[cfg(feature = "avif")]
mod avif_yuv;

pub mod tiff;

/// ICC profiles for the export color spaces (#943).
pub mod icc;

/// Edited-image export — render + encode to a deliverable file (#943).
pub mod export;
pub mod export_recipe;
#[cfg(not(target_arch = "wasm32"))]
pub mod output_file;
#[cfg(not(target_arch = "wasm32"))]
pub mod paged_file;
pub mod workflow;

/// Embedded-preview extraction shared by raw-ffi (native, file-based) and
/// raw-wasm (browser, bytes-based) — see the module doc for why this lives
/// here instead of forking per platform (#2010).
mod guarded_decoder;
pub mod preview;
pub mod preview_probe;
pub mod raster;
pub use raster::{
    decode_raster, extract_tensor, probe_raster_metadata, resize_raster, FilterAlg, RasterImage,
    RasterMetadata, ResizeFit, ResizeOptions, TensorData, TensorLayout, TensorNormalize,
};
/// AVIF's own ISO-BMFF `irot`/`imir` orientation and `Exif`/XMP item reader
/// (#3507, Task G2) — the piece `avif-parse` doesn't provide. Compiles
/// unconditionally; only its real-encoder tests need the `avif` feature.
pub mod avif_boxes;
mod jpeg_frame;
mod metadata_source;
pub mod raster_alpha;
/// `maple_raster_analyze_buf`'s read-only half of the raster surface
/// (#3507, Task G4): one JSON-in/JSON-out entry point over the metadata
/// (`raster_meta`) and stats (`raster_stats`) readers.
pub mod raster_analyze;
pub mod raster_colour;
pub mod raster_colour_lab;
pub mod raster_composite;
pub mod raster_encode;
#[cfg(feature = "avif-encode")]
pub mod raster_encode_avif;
pub mod raster_encode_jpeg;
pub mod raster_encode_png;
pub mod raster_encode_tiff;
pub mod raster_exif_author;
pub mod raster_filter;
pub(crate) mod raster_filter_chain;
pub(crate) mod raster_filter_conv;
pub mod raster_filter_ops;
pub mod raster_geometry;
pub mod raster_lab;
pub(crate) mod raster_labs;
/// Read EXIF, ICC and XMP metadata blocks straight out of a JPEG, PNG, TIFF
/// or WebP container's bytes (#3507). AVIF is Task G2.
pub mod raster_meta;
mod raster_metadata_fields;
mod raster_metadata_gif;
mod raster_orient;
pub mod raster_recipe;
pub(crate) mod raster_recipe_colour;
/// The recipe's one encode path: per-format options (#3506) in, the
/// recipe's resolved metadata (#3507) in, container bytes out.
mod raster_recipe_encode;
pub mod raster_recipe_exec;
pub mod raster_recipe_filter;
mod raster_recipe_geometry;
/// The recipe's `metadata` block: parsing (`RecipeMetadata`) and resolution
/// (`resolve_metadata`) — kept apart from `raster_recipe_exec` until the
/// PR-C/D/E per-family executor split lands (#3507).
pub mod raster_recipe_meta;
pub mod raster_recipe_output;
mod raster_recipe_resize;
pub mod raster_rotate;
pub mod raster_sharpen;
pub mod raster_stats;
pub mod raster_trim;

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

#[cfg(feature = "stage-dump")]
pub mod stage_dump;

pub mod batch_transfer;
/// Canvas zoom model and view/image mapping shared by every platform shell (#5714).
pub mod canvas;
/// The still the canvas draws until the first render (#5758); outside `canvas` because it needs the colour and view modules.
pub mod canvas_placeholder;
/// What the shared photo grid and its hosts agree on, emitted by `tools/codegen.sh`.
pub mod grid_contract;
/// Vectorscope statistics (#3272): the CPU producer/parity oracle for the GPU
/// scope pass — see `raw-gpu/src/scope.rs` and `scope_vectorscope.wgsl`.
pub mod scope;

/// What a panorama stitch costs in memory (#5835), read by maple-pano and emitted to Apple by `tools/codegen.sh`.
pub mod pano_memory;
/// The ranked search window's ladder (#4514), emitted to the API and Apple by `tools/codegen.sh`.
pub mod ranked_window;
pub mod types;
pub use types::{
    AdjustmentModel, FieldKind, FieldSpec, HighlightRecoveryMode, LocalAdjustment, Mask,
    PartialAdjustments, Point2, ToneCurveMode, WbSource, WhiteBalancePreset, ADJUSTMENT_SCHEMA,
};

pub mod transit_tokens;
pub mod ui_slider_gradients;
pub mod ui_tokens;
pub mod ui_tokens_light;

/// Capability registry — what the editor can do, where it ships, and the
/// evidence behind its `Core` / `Integrated` / `Released` state (#2430).
/// Emitted to Swift / TS / C# and the release summary by `tools/codegen.sh`.
pub mod capability_registry;
pub mod support_tiers;

pub mod xmp;

pub mod pipeline;
pub use pipeline::render_from_raw;
// Maple Pano ingest entry (#1156): scene-linear decode that stops before
// every display-prep stage, plus the metadata-only priors pass.
pub use pipeline::{
    decode_for_pano, develop_banded_for_pano, read_pano_metadata, FalloffCorrection,
    PanoBandScratch, PanoBandedIngest, PanoBlockSink, PanoIngest, PanoSourceMetadata,
};

pub mod api;
pub use api::{decode_raw, read_exif, Exif, ExifGps};

pub mod id;
pub use id::{blake3_hex, maple_id, FallbackIdHasher, IdKind, MapleId};

/// Batch-rename filename-template engine (#2628, Milestone 23 · File
/// Management). Pure string logic, no platform deps — shared by `raw-ffi`
/// (Apple C-FFI + Windows P/Invoke) and `raw-wasm` (Web) so a template
/// produces byte-identical filenames on every surface.
pub mod filename;
pub use filename::{
    render_filename, validate_filename, FilenameError, FilenameResult, RenderInputs,
    SequenceOptions, MAX_SEQUENCE_PAD_WIDTH,
};

/// `.mlut` film-look LUT codec + tetrahedral sampler (epic #2683).
pub mod film;

pub mod featured_film_looks;
/// Generated film-look catalog — see `commands::film_pack` in `maple-cli`
/// for the ingest that produces it (epic #2683, Task 5a).
pub mod film_catalog;
pub mod portra400;

#[cfg(test)]
mod raster_metadata_reader_tests;

#[cfg(test)]
mod raster_metadata_fields_tests;

#[cfg(feature = "gpu")]
pub mod gpu_host;
