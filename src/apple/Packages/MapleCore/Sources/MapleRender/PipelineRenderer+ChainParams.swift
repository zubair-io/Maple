import Foundation
import OSLog
import RawPipeline

private let pipelineLog = Logger(subsystem: "app.justmaple.aperture", category: "PipelineRenderer")

extension PipelineRenderer {
  /// Build the C-ABI `MapleAdjustmentParams` from the Swift-side model.
  /// `decodedTemperature/decodedTint` are the WB the cached buffer was
  /// decoded at by the Rust FFI (sidecar `Temperature`/`Tint` when an
  /// XMP was applied, else 6500/0). `skipAgX` flips off the AgX view
  /// transform tail — used by the non-RAW path so we don't double-
  /// tone-map already-display-encoded JPEG / HEIF input.
  /// `wbFrame` (#5377): the capture decode's frame; its creative stage
  /// replaces the white-balance delta. `nil` (non-RAW) keeps the delta.
  public static func makeParams(
    from model: AdjustmentModel,
    decodedTemperature: Double = 6500.0,
    decodedTint: Double = 0.0,
    skipAgX: Bool = false,
    iso: UInt32 = 0,
    wbFrame: WbSliderFrame? = nil,
    whitesAnchorEv: Float = .nan,
    nrSamplingScale: Float = 1,
    nrGridOrigin: SIMD2<Int32> = .zero
  ) -> MapleAdjustmentParams {
    // Diagnostic for the magenta-cast investigation: log every value the
    // Apple shell hands to the Rust slider chain. If temperature or tint
    // drift away from defaults (6500 / 0) we know the WB step in the
    // chain runs non-identity, which is what shifts the post-D65 image
    // into a colour cast.
    pipelineLog.notice(
      "makeParams MODEL: temp=\(model.temperature, format: .fixed(precision: 0)) tint=\(model.tint, format: .fixed(precision: 1)) exposure=\(model.exposure, format: .fixed(precision: 2)) contrast=\(model.contrast, format: .fixed(precision: 0)) highlights=\(model.highlights, format: .fixed(precision: 0)) shadows=\(model.shadows, format: .fixed(precision: 0)) whites=\(model.whites, format: .fixed(precision: 0)) blacks=\(model.blacks, format: .fixed(precision: 0)) vib=\(model.vibrance, format: .fixed(precision: 0)) sat=\(model.saturation, format: .fixed(precision: 0)) clarity=\(model.clarity, format: .fixed(precision: 0)) texture=\(model.texture, format: .fixed(precision: 0)) dehaze=\(model.dehaze, format: .fixed(precision: 0)) nr_lum=\(model.nrLuminance, format: .fixed(precision: 0)) | dec_temp=\(decodedTemperature, format: .fixed(precision: 0)) dec_tint=\(decodedTint, format: .fixed(precision: 1)) skip_agx=\(skipAgX)"
    )
    // Per-statement assignment (not a single ~18-arg initializer call):
    // the Swift expression-type-checker hit its complexity ceiling on
    // the literal-init form during xcodebuild after #515 grew the
    // struct to 18 fields. See #565.
    var params = MapleAdjustmentParams()
    params.whites_anchor_ev = whitesAnchorEv
    let wb = model.liveWhiteBalance(in: wbFrame)
    params.temperature = Float(wb.temperature)
    params.tint = Float(wb.tint)
    params.nr_sampling_scale = nrSamplingScale
    params.nr_grid_origin_x = nrGridOrigin.x
    params.nr_grid_origin_y = nrGridOrigin.y
    params.portra_400 = FilmCatalog.simulationCode(model.filmLook)
    params.portra_strength = Float(model.filmStrength)
    params.portra_grain = Float(model.filmGrain)
    // #4738: the CPU chain honours the model's WB method like the live
    // chain does (0 = CAT16, 1 = diagonal Rec.2020).
    params.wb_method = model.wbMethod == .diagonalRec2020 ? 1 : 0
    params.exposure = Float(model.exposure)
    params.contrast = Float(model.contrast)
    params.highlights = Float(model.highlights)
    params.shadows = Float(model.shadows)
    params.whites = Float(model.whites)
    params.blacks = Float(model.blacks)
    params.vibrance = Float(model.vibrance)
    params.saturation = Float(model.saturation)
    params.richness = Float(model.richness)
    params.clarity = Float(model.clarity)
    params.texture = Float(model.texture)
    params.nr_luminance = Float(model.nrLuminance)
    params.dehaze = Float(model.dehaze)
    params.decoded_temperature = Float(decodedTemperature)
    params.decoded_tint = Float(decodedTint)
    params.skip_agx = skipAgX ? 1 : 0
    // L3 (#515) added `look_mode: u8` to the C-ABI struct. Surface the
    // user's real Look selection (#812 removed the hard-coded `1`) so
    // the FFI chain reconstructs `Look::from(look_mode)` rather than a
    // literal. Note the f32 scene-linear chain stops at AgX and does
    // not itself apply the DisplayLookCurve — the empirical Look LUT
    // is superseded by Auto Profile (`Profile::Auto`), which the Apple
    // canvas applies via a post-encode CIColorCube (see
    // `ImageEditPipeline.processSceneLinear` + `AutoProfileLUT`).
    params.look_mode = model.look.lookMode
    // Brightness (#1102) — midtone-band gain, appended at the struct
    // tail per the look_mode ABI convention. 0 = identity.
    params.brightness = Float(model.brightness)
    // Vignette (#1109) — radial gain, appended at the struct tail per
    // the same convention. Amount 0 = identity (feather inert).
    params.vignette_amount = Float(model.vignetteAmount)
    params.vignette_feather = Float(model.vignetteFeather)
    // Film grain (#1110) — display-linear noise, appended at the
    // struct tail. Amount 0 = identity (size / roughness inert).
    params.grain_amount = Float(model.grainAmount)
    params.grain_size = Float(model.grainSize)
    params.grain_roughness = Float(model.grainRoughness)
    // Split toning (#1111) — display-linear Oklab tint, appended at
    // the struct tail. Zero saturations = identity (hues / balance
    // inert).
    params.split_tone_shadow_hue = Float(model.splitToneShadowHue)
    params.split_tone_shadow_saturation = Float(model.splitToneShadowSaturation)
    params.split_tone_highlight_hue = Float(model.splitToneHighlightHue)
    params.split_tone_highlight_saturation = Float(model.splitToneHighlightSaturation)
    params.split_tone_balance = Float(model.splitToneBalance)
    // Color Grading (#275) — the rest of the panel beyond the five
    // split_tone_* fields above, appended at the struct tail.
    params.color_grade_shadow_luminance = Float(model.colorGradeShadowLuminance)
    params.color_grade_midtone_hue = Float(model.colorGradeMidtoneHue)
    params.color_grade_midtone_saturation = Float(model.colorGradeMidtoneSaturation)
    params.color_grade_midtone_luminance = Float(model.colorGradeMidtoneLuminance)
    params.color_grade_highlight_luminance = Float(model.colorGradeHighlightLuminance)
    params.color_grade_global_hue = Float(model.colorGradeGlobalHue)
    params.color_grade_global_saturation = Float(model.colorGradeGlobalSaturation)
    params.color_grade_global_luminance = Float(model.colorGradeGlobalLuminance)
    params.color_grade_blending = Float(model.colorGradeBlending)
    params.color_grade_shadow_edge = Float(model.colorGradeShadowEdge)
    params.color_grade_highlight_edge = Float(model.colorGradeHighlightEdge)
    // HSL 8-band adjustments (#1112)
    params.hsl_hue_red = Float(model.hueAdjustmentRed)
    params.hsl_hue_orange = Float(model.hueAdjustmentOrange)
    params.hsl_hue_yellow = Float(model.hueAdjustmentYellow)
    params.hsl_hue_green = Float(model.hueAdjustmentGreen)
    params.hsl_hue_aqua = Float(model.hueAdjustmentAqua)
    params.hsl_hue_blue = Float(model.hueAdjustmentBlue)
    params.hsl_hue_purple = Float(model.hueAdjustmentPurple)
    params.hsl_hue_magenta = Float(model.hueAdjustmentMagenta)
    params.hsl_sat_red = Float(model.saturationAdjustmentRed)
    params.hsl_sat_orange = Float(model.saturationAdjustmentOrange)
    params.hsl_sat_yellow = Float(model.saturationAdjustmentYellow)
    params.hsl_sat_green = Float(model.saturationAdjustmentGreen)
    params.hsl_sat_aqua = Float(model.saturationAdjustmentAqua)
    params.hsl_sat_blue = Float(model.saturationAdjustmentBlue)
    params.hsl_sat_purple = Float(model.saturationAdjustmentPurple)
    params.hsl_sat_magenta = Float(model.saturationAdjustmentMagenta)
    params.hsl_lum_red = Float(model.luminanceAdjustmentRed)
    params.hsl_lum_orange = Float(model.luminanceAdjustmentOrange)
    params.hsl_lum_yellow = Float(model.luminanceAdjustmentYellow)
    params.hsl_lum_green = Float(model.luminanceAdjustmentGreen)
    params.hsl_lum_aqua = Float(model.luminanceAdjustmentAqua)
    params.hsl_lum_blue = Float(model.luminanceAdjustmentBlue)
    params.hsl_lum_purple = Float(model.luminanceAdjustmentPurple)
    params.hsl_lum_magenta = Float(model.luminanceAdjustmentMagenta)
    // Black & white mix (#276) — same 8-band Oklab stage as the HSL
    // fields above; `bw_active` non-zero switches it into its
    // monochrome path (chroma forced to zero, `bw_mix_*` become the
    // per-band luminance weights).
    params.bw_active = model.blackWhite == .on ? 1 : 0
    params.bw_mix_red = Float(model.grayMixerRed)
    params.bw_mix_orange = Float(model.grayMixerOrange)
    params.bw_mix_yellow = Float(model.grayMixerYellow)
    params.bw_mix_green = Float(model.grayMixerGreen)
    params.bw_mix_aqua = Float(model.grayMixerAqua)
    params.bw_mix_blue = Float(model.grayMixerBlue)
    params.bw_mix_purple = Float(model.grayMixerPurple)
    params.bw_mix_magenta = Float(model.grayMixerMagenta)
    // Target display primaries (#1337): stays PERMANENTLY hardcoded sRGB
    // (0) on the CPU chain — this is NOT the field the P3 canvas toggle
    // wires (#1338, #3190). `apply_scene_linear_chain` only runs
    // `display_encode` inline when target_primaries != Srgb; at Srgb it
    // stops at DisplayLinearRec2020 and leaves the encode to the
    // SEPARATE `encodeDisplayViaFFI` / `PipelineRenderer.
    // encodeDisplay` call below, which takes its OWN independent
    // `targetPrimaries` argument. Flipping THIS field to P3 would make
    // the chain call already primaries-convert to P3, and the encode
    // call would then wrongly re-interpret that P3 buffer as Rec2020
    // and re-convert it — a double-transform, not a toggle. So this
    // field must stay `0` forever regardless of `CanvasColorSpace`;
    // `ImageEditPipeline.encodeDisplayViaFFI(_:targetPrimaries:)`
    // and `applyChainAndEncodeViaFusedFFI(...targetPrimaries:)` are
    // where `CanvasColorSpace.current` actually reaches the CPU path.
    params.target_primaries = 0
    // Input shape (#1331): the CPU chain (MapleAdjustmentParams) uses `input_shape`
    // only for the WB-identity collapse; the AgX skip is `skip_agx`, not this field.
    // 0 = PostDcpRec2020Fp16 (RAW path) — both RAW and non-RAW callers leave it 0
    // here because the non-RAW CPU path already handles WB via `decodedTemperature`.
    params.input_shape = 0
    // Noise profile (PR #1709 review finding): noise_profile_ptr / noise_profile_len
    // carry a pointer into a caller-owned [Float] buffer and MUST NOT outlive that
    // buffer. They are left zero here (null / 0) so `MapleAdjustmentParams` is safe
    // to copy and store. The actual pointer is set on the local `var p` copy inside
    // `applySceneLinearChain` via `withUnsafeBufferPointer`, scoped to the FFI call.
    params.noise_profile_ptr = nil
    params.noise_profile_len = 0
    // ISO speed (PR #1709): 0 = unknown; Rust side maps 0 → 100 as a safe default.
    params.iso = iso
    // Sharpen + chroma NR (#1043) — the chain runs both at their canonical
    // scene-linear positions now that the post-AgX Metal kernels are gone,
    // so the CPU fallback and the wgpu live chain apply the same stages in
    // the same order. `RawCoreBridge.stripAppleGPUStages` keeps zeroing
    // them in the DECODE model, so this is still the single application.
    params.sharpen_amount = Float(model.sharpenAmount)
    params.sharpen_radius = Float(model.sharpenRadius)
    params.sharpen_detail = Float(model.sharpenDetail)
    params.sharpen_masking = Float(model.sharpenMasking)
    params.nr_color = Float(model.nrColor)
    // Defringe (#3411) — the per-tick half of the profile-free lens
    // corrections, at develop's 12a slot between dehaze and local
    // adjustments. `stripAppleGPUStages` zeroes these six in the DECODE
    // model, so this is the single application. (`autoLateralCa` is the
    // decode-product half and never reaches a per-tick params struct.)
    params.defringe_purple_amount = Float(model.defringePurpleAmount)
    params.defringe_purple_hue_lo = Float(model.defringePurpleHueLo)
    params.defringe_purple_hue_hi = Float(model.defringePurpleHueHi)
    params.defringe_green_amount = Float(model.defringeGreenAmount)
    params.defringe_green_hue_lo = Float(model.defringeGreenHueLo)
    params.defringe_green_hue_hi = Float(model.defringeGreenHueHi)
    // The capture decode's creative stage (#5377): the chain renders the
    // capture result at the absolute slider pair. The frame must outlive
    // the FFI call these params are passed to.
    wbFrame?.fill(&params)
    return params
  }

  /// Run the Rust per-tick scene-linear chain (white_balance → tone →
  /// vibrance → saturation → clarity → texture → dehaze → vignette →
  /// sharpen → nr_luminance → nr_color → AgX) over an already-decoded
  /// f32 RGBA buffer.
  ///
  /// Input data layout: packed f32 RGBA, row-major, 16 bytes/pixel,
  /// `extendedLinearITUR_2020` colourspace, straight alpha.
  ///
  /// Output is the same dimensions / layout, post-AgX
  /// (`DisplayLinearRec2020`, [0,1]) when `params.skip_agx == 0`, or
  /// scene-linear (`SceneLinearRec2020`) when `skip_agx != 0`. The
  /// caller wraps it straight back into a `CIImage` — nothing runs
  /// between this call and the display encode any more (#1043 retired
  /// the post-AgX sharpen / nr_color Metal kernels).
  ///
  /// Architectural intent: the per-stage Metal kernel chain on the
  /// Apple side was a duplicate implementation of the canonical Rust
  /// pipeline. This entry calls the Rust functions directly so Apple
  /// and Rust can never drift — see
  /// `pipeline::apply_scene_linear_chain_f32` in raw-core.
  ///
  /// Migrated from fp16 to f32 in #487: the fp16 entry silently
  /// round-tripped the scene buffer through 16-bit precision every
  /// slider tick, undoing the f32 storage win of #482. The f32 entry
  /// keeps the working precision intact end-to-end through the chain.
  ///
  /// `inputBytes` must be exactly `16 * width * height` bytes (each
  /// pixel = 4 f32 lanes). Throws on size mismatch or chain failure.
}
