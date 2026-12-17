//! Cross-platform codegen for raw-core canonical schemas.
//!
//! Schemas include:
//!
//! - `color-labels` (`raw_core::color_labels::COLOR_LABELS`) — culling XMP
//!   wire values for Swift, API/Web TypeScript and Windows C#.
//! - `adjustment` (`raw_core::types::ADJUSTMENT_SCHEMA`, ticket #118) — slider
//!   range constants, the canonical field-name enum, the TS interface, and
//!   the TS default factory. Swift defaults stay hand-written in
//!   `AdjustmentModel.swift` so per-field doc-comments can live next to
//!   each `let` (per #326, sharpen converges to 40 / 1.0 / 25 / 0). Emitter
//!   lives in `adjustment.rs` next to this file.
//! - `ui-tokens` (`raw_core::ui_tokens::{COLOR_TOKENS, MOTION_TOKENS,
//!   RADIUS_TOKENS, SPACING_TOKENS}`, ticket #606) — design-system colors,
//!   motion specs, radius, and spacing. Swift/TS/SCSS emitters live in
//!   `ui_tokens.rs`; the WinUI/XAML emitter lives in `ui_tokens_xaml.rs`,
//!   both next to this file.
//! - `film-catalog` (`raw_core::film_catalog::FILM_CATALOG`, epic #2683
//!   Task 6) — the FilmCategory enum/union, the FilmLookEntry shape, and
//!   the full catalog. Emitter lives in `film_catalog.rs` next to this
//!   file.
//! - `capability-registry` (`raw_core::capability_registry::
//!   CAPABILITY_REGISTRY` + the evidence records under
//!   `--evidence-dir`, ticket #2430) — every editor capability with its
//!   computed `core` / `integrated` / `released` state, to Swift, TS, C#,
//!   and the markdown + JSON release summaries. Emitters live in
//!   `capability_registry.rs` and `capability_summary.rs`.
//!
//! Driven from `tools/codegen.sh`. The codegen-drift CI gate
//! (`.github/workflows/cross.yml`) runs the script then `git diff
//! --exit-code` so hand-edits to `Generated/` files fail fast.

mod adjustment;
mod adjustment_api;
mod adjustment_cs;
mod adjustment_groups;
mod adjustment_tables;
mod adjustment_transfer;
mod adjustment_ts_enums;
mod airport_tokens;
mod auto_fit_codes;
mod batch_transfer_contract;
mod canvas_overlay;
mod capability_registry;
mod capability_summary;
mod color_labels;
mod color_matrices;
mod export_recipe;
mod ffi_status;
mod filename;
mod film_catalog;
mod local_mask_wire;
mod maple_id;
mod pano_memory;
mod ranked_window;
mod raster_recipe;
mod scope_targets;
mod seam_constraints;
mod support_evidence;
mod support_tiers;
mod support_tiers_cs;
mod support_tiers_summary;
mod ui_tokens;
mod ui_tokens_xaml;
mod white_balance_presets;
mod workflow;

use std::fs;
use std::path::PathBuf;

use clap::{Parser, ValueEnum};
use raw_core::capability_registry::{Evidence, CAPABILITY_REGISTRY};
use raw_core::film_catalog::FILM_CATALOG;
use raw_core::support_tiers::SupportRegistry;
use raw_core::types::ADJUSTMENT_SCHEMA;
use raw_core::ui_tokens::{COLOR_TOKENS, MOTION_TOKENS, RADIUS_TOKENS, SPACING_TOKENS};

use adjustment::{emit_swift, emit_ts};
use adjustment_tables::emit_ts_tables;

#[derive(Copy, Clone, Debug, ValueEnum)]
enum Target {
    Rust,
    Swift,
    Ts,
    /// TypeScript field-lookup tables (`ADJUSTMENT_RANGES` + the copy/paste
    /// group tables) — only valid for `--schema adjustment`. Split into its
    /// own output file (#2683) so neither generated TS file grows toward
    /// the 600-line hard budget as `ADJUSTMENT_SCHEMA` gains fields; see
    /// `adjustment_tables::emit_ts_tables`.
    TsTables,
    /// SCSS / CSS custom-property output. Only valid for `--schema ui-tokens`;
    /// the adjustment schema has no SCSS surface.
    Scss,
    /// WGSL output. Only valid for `--schema color-matrices` (epic #925 P2 /
    /// #990) — emits the GPU scene-linear kernels' baked color matrices.
    Wgsl,
    /// WinUI XAML `ResourceDictionary` output. Only valid for `--schema
    /// ui-tokens`; closes the Windows codegen gap tracked under milestone
    /// #22 — `Themes/Tokens.xaml` was previously hand-mirrored.
    Xaml,
    /// C# output — the WinUI shell's copies. Valid for `--schema
    /// capability-registry` (#2430), `--schema support-tiers`, `--schema
    /// export-recipe`, and `--schema white-balance-presets` (#2434).
    Cs,
    /// Markdown release summary. Only valid for `--schema
    /// capability-registry` (#2430).
    Md,
    /// JSON release summary. Only valid for `--schema capability-registry`
    /// (#2430).
    Json,
    /// Kotlin output for the Android app (`adjustment-transfer` #5900, `seam-constraints` #5991).
    Kotlin,
}

#[derive(Copy, Clone, Debug, ValueEnum, PartialEq, Eq)]
enum Schema {
    LocalMaskWire,
    /// Canvas overlay primitive tags and uniform capacity (#5715).
    CanvasOverlay,
    /// Broadcast graticule directions from the shared Rec.709 scope producer.
    ScopeTargets,
    /// Auto Profile fit return codes for the WinUI host (#5458).
    AutoFitCodes,
    /// maple_id derivation version for device id caches (#5106).
    MapleId,
    /// Culling metadata XMP vocabulary, with no pixel-processing behavior.
    ColorLabels,
    /// Portable filename vocabulary (#3990).
    Filename,
    ExportRecipe,
    Workflow,
    /// Raster operation and encoder wire types (#3553).
    RasterRecipe,
    /// `raw_core::types::ADJUSTMENT_SCHEMA` — slider ranges, field-name enums,
    /// TS interface + default factory.
    Adjustment,
    /// Editor calibration/tuning split from the Swift adjustment model.
    EditorTuning,
    /// API preset scalar validation tables (#3663).
    AdjustmentApi,
    /// The ranked search window's ladder (#4545).
    RankedWindow,
    /// The panorama stitch's memory model (#5835).
    PanoMemory,
    SeamConstraints,
    /// raw-ffi develop statuses the API acts on (#5499).
    FfiStatus,
    /// Per-field batch transfer decisions (#3311).
    AdjustmentTransfer,
    /// Durable batch progress and outcome DTOs (#3311).
    BatchTransfer,
    /// Shared result shapes consumed by the existing API job runner (#3311).
    BatchTransferApi,
    /// `raw_core::ui_tokens::{COLOR_TOKENS, MOTION_TOKENS, RADIUS_TOKENS,
    /// SPACING_TOKENS}` — design-system color hex strings, motion
    /// duration/easing pairs, radius, and spacing. Ticket #606.
    UiTokens,
    /// `raw_core::airport_tokens` — the Airport 2 design system.
    AirportTokens,
    /// Oklab + Rec.2020/sRGB color matrices (forward + inverse). WGSL target:
    /// the full nine-matrix set the GPU scene-linear kernels bake in (epic
    /// #925 P2 / #990). TS target: `M_SRGB_TO_REC2020` only — the one matrix
    /// `image-utils.ts`'s non-RAW ingestion path consumes (#1944).
    ColorMatrices,
    Portra400,
    /// `raw_core::film_catalog::FILM_CATALOG` — the FilmCategory enum/union,
    /// the FilmLookEntry shape, and the full 100-entry catalog (epic #2683,
    /// Task 6).
    FilmCatalog,
    /// `raw_core::capability_registry::CAPABILITY_REGISTRY` judged against
    /// the evidence records in `--evidence-dir` (#2430).
    CapabilityRegistry,
    /// `raw_core::support_tiers` — the camera / lens support tiers, computed
    /// from the same evidence records plus the bundled profile index
    /// (#2440).
    SupportTiers,
    /// Named XMP illuminants and white-balance derivation version (#3307).
    WhiteBalancePresets,
}

#[derive(Parser, Debug)]
#[command(
    name = "codegen",
    about = "Emit Swift / TS / SCSS shape declarations from raw-core canonical schemas"
)]
struct Cli {
    /// Which canonical schema to emit. Defaults to `adjustment` for back-compat
    /// with the original single-schema codegen.
    #[arg(long, value_enum, default_value_t = Schema::Adjustment)]
    schema: Schema,
    #[arg(long, value_enum)]
    target: Target,
    #[arg(long)]
    out: PathBuf,
    /// Directory of `<source>.json` evidence records
    /// (`test-fixtures/qualification/`). Required by `--schema
    /// capability-registry`; corpus paths resolve against `--repo-root`.
    #[arg(long)]
    evidence_dir: Option<PathBuf>,
    /// Repository root the evidence corpora resolve against (defaults to
    /// the current directory).
    #[arg(long, default_value = ".")]
    repo_root: PathBuf,
}

fn load_evidence(cli: &Cli) -> Evidence {
    let Some(dir) = cli.evidence_dir.as_ref() else {
        eprintln!("codegen: this schema needs --evidence-dir");
        std::process::exit(2);
    };
    match Evidence::load(&cli.repo_root, dir) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("codegen: cannot load evidence: {e}");
            std::process::exit(2);
        }
    }
}

fn main() {
    let cli = Cli::parse();
    let out = match (cli.schema, cli.target) {
        (Schema::LocalMaskWire, target) => local_mask_wire::emit(target),
        (Schema::CanvasOverlay, target) => canvas_overlay::emit(target).unwrap_or_else(|| {
            eprintln!("canvas-overlay supports rust / wgsl");
            std::process::exit(2);
        }),
        (Schema::MapleId, Target::Swift) => maple_id::emit_swift(),
        (Schema::MapleId, Target::Ts) => maple_id::emit_ts(),
        (Schema::MapleId, _) => {
            eprintln!("maple-id supports swift / ts");
            std::process::exit(2);
        }
        (Schema::FfiStatus, Target::Ts) => ffi_status::emit_ts(),
        (Schema::FfiStatus, _) => {
            eprintln!("ffi-status supports ts");
            std::process::exit(2);
        }
        (Schema::RankedWindow, Target::Swift) => ranked_window::emit_swift(),
        (Schema::RankedWindow, Target::Ts) => ranked_window::emit_ts(),
        (Schema::RankedWindow, _) => {
            eprintln!("ranked-window supports swift / ts");
            std::process::exit(2);
        }
        (Schema::PanoMemory, Target::Swift) => pano_memory::emit_swift(),
        (Schema::PanoMemory, _) => {
            eprintln!("pano-memory supports swift");
            std::process::exit(2);
        }
        (Schema::SeamConstraints, Target::Swift) => seam_constraints::emit_swift(),
        (Schema::SeamConstraints, Target::Kotlin) => seam_constraints::emit_kotlin(),
        (Schema::SeamConstraints, _) => {
            eprintln!("seam-constraints supports swift / kotlin");
            std::process::exit(2);
        }
        (Schema::Filename, target) => filename::emit(target),
        (Schema::ColorLabels, Target::Swift) => color_labels::emit_swift(),
        (Schema::ColorLabels, Target::Ts) => color_labels::emit_ts(),
        (Schema::ColorLabels, Target::Cs) => color_labels::emit_cs(),
        (Schema::ColorLabels, _) => {
            eprintln!("color-labels supports swift / ts / cs");
            std::process::exit(2);
        }
        (Schema::Workflow, Target::Ts) => workflow::emit_ts(),
        (Schema::Workflow, Target::Swift) => workflow::emit_swift(),
        (Schema::Workflow, _) => {
            eprintln!("workflow supports ts / swift");
            std::process::exit(2);
        }
        (Schema::ExportRecipe, Target::Ts) => export_recipe::emit_ts(),
        (Schema::ExportRecipe, Target::Swift) => export_recipe::emit_swift(),
        (Schema::ExportRecipe, Target::Cs) => export_recipe::emit_cs(),
        (Schema::ExportRecipe, _) => {
            eprintln!("export-recipe supports ts / swift / cs");
            std::process::exit(2);
        }
        (Schema::BatchTransferApi, Target::Ts) => batch_transfer_contract::emit_api(),
        (Schema::BatchTransferApi, _) => {
            eprintln!("codegen: --schema batch-transfer-api supports only the ts target");
            std::process::exit(2);
        }
        (Schema::BatchTransfer, Target::Swift) => batch_transfer_contract::emit(true),
        (Schema::BatchTransfer, Target::Ts) => batch_transfer_contract::emit(false),
        (Schema::BatchTransfer, _) => {
            eprintln!("codegen: --schema batch-transfer supports only swift / ts targets");
            std::process::exit(2);
        }
        (Schema::AdjustmentTransfer, Target::Ts) => adjustment_transfer::emit_ts(),
        (Schema::AdjustmentTransfer, Target::Swift) => adjustment_transfer::emit_swift(),
        (Schema::AdjustmentTransfer, Target::Kotlin) => adjustment_transfer::emit_kotlin(),
        (Schema::AdjustmentTransfer, _) => {
            eprintln!(
                "codegen: --schema adjustment-transfer supports only swift / ts / kotlin targets"
            );
            std::process::exit(2);
        }
        (Schema::AutoFitCodes, Target::Cs) => auto_fit_codes::emit_cs(),
        (Schema::AutoFitCodes, Target::Ts) => auto_fit_codes::emit_ts(),
        (Schema::AutoFitCodes, _) => {
            eprintln!("auto-fit-codes supports cs / ts");
            std::process::exit(2);
        }
        (Schema::ScopeTargets, Target::Cs) => scope_targets::emit_cs(),
        (Schema::ScopeTargets, _) => {
            eprintln!("scope-targets supports cs");
            std::process::exit(2);
        }
        (Schema::WhiteBalancePresets, Target::Swift) => white_balance_presets::emit_swift(),
        (Schema::WhiteBalancePresets, Target::Ts) => white_balance_presets::emit_ts(),
        (Schema::WhiteBalancePresets, Target::Cs) => white_balance_presets::emit_cs(),
        (Schema::WhiteBalancePresets, _) => {
            eprintln!(
                "codegen: --schema white-balance-presets supports only swift / ts / cs targets"
            );
            std::process::exit(2);
        }
        (Schema::RasterRecipe, Target::Ts) => raster_recipe::emit_ts(),
        (Schema::RasterRecipe, _) => {
            eprintln!("raster-recipe supports ts");
            std::process::exit(2);
        }
        (Schema::AdjustmentApi, Target::Ts) => adjustment_api::emit_ts(ADJUSTMENT_SCHEMA),
        (Schema::AdjustmentApi, _) => {
            eprintln!("adjustment-api supports ts");
            std::process::exit(2);
        }
        (Schema::EditorTuning, Target::Swift) => adjustment::emit_swift_editor_tuning(),
        (Schema::EditorTuning, _) => {
            eprintln!("editor-tuning supports swift");
            std::process::exit(2);
        }
        (Schema::Adjustment, Target::Swift) => emit_swift(ADJUSTMENT_SCHEMA),
        (Schema::Adjustment, Target::Ts) => emit_ts(ADJUSTMENT_SCHEMA),
        (Schema::Adjustment, Target::TsTables) => emit_ts_tables(ADJUSTMENT_SCHEMA),
        (Schema::Adjustment, Target::Cs) => adjustment_cs::emit_cs(),
        (
            Schema::Adjustment,
            Target::Scss | Target::Wgsl | Target::Xaml | Target::Md | Target::Json | Target::Kotlin,
        ) => {
            eprintln!(
                "codegen: --schema adjustment supports only swift / ts / ts-tables / cs targets"
            );
            std::process::exit(2);
        }
        (Schema::UiTokens, Target::Swift) => {
            ui_tokens::emit_swift(COLOR_TOKENS, MOTION_TOKENS, RADIUS_TOKENS, SPACING_TOKENS)
        }
        (Schema::UiTokens, Target::Ts) => {
            ui_tokens::emit_ts(COLOR_TOKENS, MOTION_TOKENS, RADIUS_TOKENS, SPACING_TOKENS)
        }
        (Schema::UiTokens, Target::Scss) => {
            ui_tokens::emit_scss(COLOR_TOKENS, MOTION_TOKENS, RADIUS_TOKENS, SPACING_TOKENS)
        }
        (Schema::UiTokens, Target::Xaml) => {
            ui_tokens_xaml::emit_xaml(COLOR_TOKENS, RADIUS_TOKENS, SPACING_TOKENS)
        }
        (
            Schema::UiTokens,
            Target::TsTables
            | Target::Wgsl
            | Target::Cs
            | Target::Md
            | Target::Json
            | Target::Kotlin,
        ) => {
            eprintln!("codegen: --schema ui-tokens has no ts-tables / WGSL target");
            std::process::exit(2);
        }
        (Schema::AirportTokens, Target::Swift) => airport_tokens::emit_swift(),
        (Schema::AirportTokens, Target::Ts) => airport_tokens::emit_ts(),
        (Schema::AirportTokens, Target::Scss) => airport_tokens::emit_scss(),
        (Schema::AirportTokens, _) => {
            eprintln!("codegen: --schema airport-tokens supports only swift / ts / scss targets");
            std::process::exit(2);
        }
        (Schema::ColorMatrices, Target::Wgsl) => color_matrices::emit_wgsl(),
        (Schema::ColorMatrices, Target::Ts) => color_matrices::emit_ts(),
        (
            Schema::ColorMatrices,
            Target::Swift
            | Target::Scss
            | Target::TsTables
            | Target::Xaml
            | Target::Cs
            | Target::Md
            | Target::Json
            | Target::Kotlin,
        ) => {
            eprintln!("codegen: --schema color-matrices supports only the wgsl / ts targets");
            std::process::exit(2);
        }
        (Schema::Portra400, Target::Wgsl) => raw_core::portra400::shader_constants(),
        (Schema::Portra400, _) => {
            eprintln!("codegen: --schema portra400 supports only the wgsl target");
            std::process::exit(2);
        }
        (Schema::FilmCatalog, Target::Swift) => film_catalog::emit_swift(FILM_CATALOG),
        (Schema::FilmCatalog, Target::Ts) => film_catalog::emit_ts(FILM_CATALOG),
        (Schema::FilmCatalog, Target::Cs) => film_catalog::emit_cs(FILM_CATALOG),
        (
            Schema::FilmCatalog,
            Target::TsTables
            | Target::Scss
            | Target::Wgsl
            | Target::Xaml
            | Target::Md
            | Target::Json
            | Target::Kotlin,
        ) => {
            eprintln!("codegen: --schema film-catalog supports only the swift / ts / cs targets");
            std::process::exit(2);
        }
        (Schema::CapabilityRegistry, Target::Swift) => {
            capability_registry::emit_swift(CAPABILITY_REGISTRY, &load_evidence(&cli))
        }
        (Schema::CapabilityRegistry, Target::Ts) => {
            capability_registry::emit_ts(CAPABILITY_REGISTRY, &load_evidence(&cli))
        }
        (Schema::CapabilityRegistry, Target::Cs) => {
            capability_registry::emit_cs(CAPABILITY_REGISTRY, &load_evidence(&cli))
        }
        (Schema::CapabilityRegistry, Target::Md) => {
            capability_summary::emit_md(CAPABILITY_REGISTRY, &load_evidence(&cli))
        }
        (Schema::CapabilityRegistry, Target::Json) => {
            capability_summary::emit_json(CAPABILITY_REGISTRY, &load_evidence(&cli))
        }
        (
            Schema::CapabilityRegistry,
            Target::TsTables | Target::Scss | Target::Wgsl | Target::Xaml | Target::Kotlin,
        ) => {
            eprintln!(
                "codegen: --schema capability-registry supports only the swift / ts / cs / md / json targets"
            );
            std::process::exit(2);
        }
        (Schema::SupportTiers, Target::Cs) => {
            let evidence = load_evidence(&cli);
            support_tiers_cs::emit_cs(&SupportRegistry::compute(&evidence), &evidence)
        }
        (Schema::SupportTiers, Target::Swift) => {
            let evidence = load_evidence(&cli);
            support_tiers::emit_swift(&SupportRegistry::compute(&evidence), &evidence)
        }
        (Schema::SupportTiers, Target::Ts) => {
            let evidence = load_evidence(&cli);
            support_tiers::emit_ts(&SupportRegistry::compute(&evidence), &evidence)
        }
        (Schema::SupportTiers, Target::Md) => {
            let evidence = load_evidence(&cli);
            support_tiers_summary::emit_md(&SupportRegistry::compute(&evidence), &evidence)
        }
        (Schema::SupportTiers, Target::Json) => {
            let evidence = load_evidence(&cli);
            support_tiers_summary::emit_json(&SupportRegistry::compute(&evidence), &evidence)
        }
        (
            Schema::SupportTiers,
            Target::TsTables | Target::Scss | Target::Wgsl | Target::Xaml | Target::Kotlin,
        ) => {
            eprintln!(
                "codegen: --schema support-tiers supports only the swift / ts / cs / md / json targets"
            );
            std::process::exit(2);
        }
        (_, Target::Rust) => {
            eprintln!(
                "codegen: --target rust is supported only by local-mask-wire / canvas-overlay"
            );
            std::process::exit(2);
        }
    };
    if let Some(parent) = cli.out.parent() {
        fs::create_dir_all(parent).expect("create parent dir");
    }
    fs::write(&cli.out, out).expect("write generated file");
}

/// Match swift-format's two-space indentation in the legacy four-space templates.
/// Keep generation platform-independent; codegen also runs on Linux CI.
fn swift_indentation(source: &str) -> String {
    source
        .lines()
        .map(|line| {
            let spaces = line.bytes().take_while(|b| *b == b' ').count();
            format!("{}{}\n", " ".repeat(spaces / 2), &line[spaces..])
        })
        .collect()
}

/// snake_case -> camelCase. `temperature` -> `temperature`,
/// `sharpen_amount` -> `sharpenAmount`.
pub(crate) fn camel_case(snake: &str) -> String {
    let mut out = String::with_capacity(snake.len());
    let mut upper_next = false;
    for ch in snake.chars() {
        if ch == '_' {
            upper_next = true;
        } else if upper_next {
            out.extend(ch.to_uppercase());
            upper_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}
