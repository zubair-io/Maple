// PresetAdjustmentBridge.swift — preset ↔ AdjustmentModel mapping (#1115).
//
// Capture (save-preset) walks every canonical `FieldName` and records the
// NON-DEFAULT values as a sparse map; apply merges a sparse map back into
// a model. Both directions are defensive by design — storage is validated
// at save time, but presets written by NEWER schema versions (or by the
// web, whose generated model carries fields the Swift struct doesn't have
// yet) flow through here too:
//
//   - unknown keys → skipped on apply (they stay preserved in the document)
//   - numeric fields → must be finite; clamped to the canonical generated
//     range
//   - enum fields → applied only when the value is a known variant
//
// The deprecated `capture_sharpening_radius` alias (read-only even in the
// XMP layer; see `XMPSerialization+ParseAttrs.swift`) maps to nil below:
// never captured, skipped on apply, preserved in storage. `auto_exposure`
// (#1387) is a Swift enum field like `highlightRecovery` / `profile` —
// captured and applied below, not routed through this passthrough list.
//
// `wb_method` remains outside this preset bridge. `tone_curve_mode` is
// captured and applied as a known string enum alongside the exposed editor mode.
//
// The four `tone_curve_*` point curves (#366) map to nil for a different
// reason: the Swift model DOES carry them, but a preset `fields` map is a
// flat scalar map on every client, so a structured curve has nowhere to go.
// Curve presets land with the curve editor (#367).
//
// `film_look` (#2720) is a free-form string, not a closed rawValue enum —
// captured/applied as `.string` verbatim (including the empty string, the
// canonical "no look" / explicit-clear value), mirroring web's
// `FREE_FORM_STRING_FIELDS` (`preset-model.ts`) and the API's
// `allowsEmptyString` (`adjustment-fields.ts`).

import Foundation

extension AdjustmentModel.FieldName {
  /// Key path into the Swift model for numeric schema fields; nil for
  /// enum-valued fields and for fields the Swift model doesn't carry.
  package var numericKeyPath: WritableKeyPath<AdjustmentModel, Double>? {
    switch self {
    case .temperature: return \.temperature
    case .tint: return \.tint
    case .exposure: return \.exposure
    case .contrast: return \.contrast
    case .brightness: return \.brightness
    case .highlights: return \.highlights
    case .shadows: return \.shadows
    case .whites: return \.whites
    case .blacks: return \.blacks
    case .parametricHighlights: return \.parametricHighlights
    case .parametricLights: return \.parametricLights
    case .parametricDarks: return \.parametricDarks
    case .parametricShadows: return \.parametricShadows
    // ACR's parametric split points (#2320) — the Swift model carries
    // them as ordinary scalars, so they capture/apply like any other
    // numeric field even though the curve builder does not yet consume
    // them (#3152).
    case .parametricShadowSplit: return \.parametricShadowSplit
    case .parametricMidtoneSplit: return \.parametricMidtoneSplit
    case .parametricHighlightSplit: return \.parametricHighlightSplit
    case .vibrance: return \.vibrance
    case .saturation: return \.saturation
    case .richness: return \.richness
    case .clarity: return \.clarity
    case .texture: return \.texture
    case .sharpenAmount: return \.sharpenAmount
    case .sharpenRadius: return \.sharpenRadius
    case .sharpenDetail: return \.sharpenDetail
    case .sharpenMasking: return \.sharpenMasking
    case .captureSharpeningAmount: return \.captureSharpeningAmount
    case .captureSharpeningSigma: return \.captureSharpeningSigma
    case .nrLuminance: return \.nrLuminance
    case .nrColor: return \.nrColor
    case .dehaze: return \.dehaze
    case .vignetteAmount: return \.vignetteAmount
    case .vignetteFeather: return \.vignetteFeather
    case .grainAmount: return \.grainAmount
    case .grainSize: return \.grainSize
    case .grainRoughness: return \.grainRoughness
    case .splitToneShadowHue: return \.splitToneShadowHue
    case .splitToneShadowSaturation: return \.splitToneShadowSaturation
    case .splitToneHighlightHue: return \.splitToneHighlightHue
    case .splitToneHighlightSaturation: return \.splitToneHighlightSaturation
    case .splitToneBalance: return \.splitToneBalance
    // Color Grading (#275) — the rest of the panel beyond the five
    // `splitTone*` fields above.
    case .colorGradeShadowLuminance: return \.colorGradeShadowLuminance
    case .colorGradeMidtoneHue: return \.colorGradeMidtoneHue
    case .colorGradeMidtoneSaturation: return \.colorGradeMidtoneSaturation
    case .colorGradeMidtoneLuminance: return \.colorGradeMidtoneLuminance
    case .colorGradeHighlightLuminance: return \.colorGradeHighlightLuminance
    case .colorGradeGlobalHue: return \.colorGradeGlobalHue
    case .colorGradeGlobalSaturation: return \.colorGradeGlobalSaturation
    case .colorGradeGlobalLuminance: return \.colorGradeGlobalLuminance
    case .colorGradeBlending: return \.colorGradeBlending
    case .colorGradeShadowEdge: return \.colorGradeShadowEdge
    case .colorGradeHighlightEdge: return \.colorGradeHighlightEdge
    // HSL 8-band per-channel adjustments (#1112).
    case .hueAdjustmentRed: return \.hueAdjustmentRed
    case .hueAdjustmentOrange: return \.hueAdjustmentOrange
    case .hueAdjustmentYellow: return \.hueAdjustmentYellow
    case .hueAdjustmentGreen: return \.hueAdjustmentGreen
    case .hueAdjustmentAqua: return \.hueAdjustmentAqua
    case .hueAdjustmentBlue: return \.hueAdjustmentBlue
    case .hueAdjustmentPurple: return \.hueAdjustmentPurple
    case .hueAdjustmentMagenta: return \.hueAdjustmentMagenta
    case .saturationAdjustmentRed: return \.saturationAdjustmentRed
    case .saturationAdjustmentOrange: return \.saturationAdjustmentOrange
    case .saturationAdjustmentYellow: return \.saturationAdjustmentYellow
    case .saturationAdjustmentGreen: return \.saturationAdjustmentGreen
    case .saturationAdjustmentAqua: return \.saturationAdjustmentAqua
    case .saturationAdjustmentBlue: return \.saturationAdjustmentBlue
    case .saturationAdjustmentPurple: return \.saturationAdjustmentPurple
    case .saturationAdjustmentMagenta: return \.saturationAdjustmentMagenta
    case .luminanceAdjustmentRed: return \.luminanceAdjustmentRed
    case .luminanceAdjustmentOrange: return \.luminanceAdjustmentOrange
    case .luminanceAdjustmentYellow: return \.luminanceAdjustmentYellow
    case .luminanceAdjustmentGreen: return \.luminanceAdjustmentGreen
    case .luminanceAdjustmentAqua: return \.luminanceAdjustmentAqua
    case .luminanceAdjustmentBlue: return \.luminanceAdjustmentBlue
    case .luminanceAdjustmentPurple: return \.luminanceAdjustmentPurple
    case .luminanceAdjustmentMagenta: return \.luminanceAdjustmentMagenta
    // Black & white mix (#276) — eight gray-mixer weights.
    case .grayMixerRed: return \.grayMixerRed
    case .grayMixerOrange: return \.grayMixerOrange
    case .grayMixerYellow: return \.grayMixerYellow
    case .grayMixerGreen: return \.grayMixerGreen
    case .grayMixerAqua: return \.grayMixerAqua
    case .grayMixerBlue: return \.grayMixerBlue
    case .grayMixerPurple: return \.grayMixerPurple
    case .grayMixerMagenta: return \.grayMixerMagenta
    // Decode-time chroma pre-filter (#1104) — numeric decode-product
    // field; capture/apply like any slider.
    case .chromaPrefilter: return \.chromaPrefilter
    // BM3D deep denoise (#1105) — numeric decode-product field.
    case .deepDenoise: return \.deepDenoise
    // DNG lens corrections (#376) — numeric decode-product fields; the
    // `.lensProfileEnable` master switch is the enum half, below.
    case .lensCorrectionDistortion: return \.lensCorrectionDistortion
    case .lensCorrectionCa: return \.lensCorrectionCa
    case .lensCorrectionVignetting: return \.lensCorrectionVignetting
    // Profile-free defringe (#3411) — numeric per-tick fields; the
    // `.autoLateralCa` checkbox is the enum half, below.
    case .defringePurpleAmount: return \.defringePurpleAmount
    case .defringePurpleHueLo: return \.defringePurpleHueLo
    case .defringePurpleHueHi: return \.defringePurpleHueHi
    case .defringeGreenAmount: return \.defringeGreenAmount
    case .defringeGreenHueLo: return \.defringeGreenHueLo
    case .defringeGreenHueHi: return \.defringeGreenHueHi
    // Film-look blend strength (epic #2683) — numeric, like every other
    // blend-strength field.
    case .filmStrength: return \.filmStrength
    case .filmGrain: return \.filmGrain
    // Deprecated alias — no Swift property (see AdjustmentModel docs).
    case .captureSharpeningRadius: return nil
    // Enum-valued fields have no *numeric* key path. `.highlightRecovery`
    // / `.autoExposure` / `.look` / `.profile` / `.hotPixelSuppression` /
    // `.blackWhite` / `.lensProfileEnable` are captured and applied as a
    // string enum below instead, including `.toneCurveMode`. `.wbMethod`
    // remains outside this bridge (see the file header).
    // #2434 provenance detail: raw-core's NON_COPYABLE_FIELDS — a look
    // must not carry one image's sample point or derivation version, so
    // they are invisible to presets and to the group merge, like the
    // deprecated `captureSharpeningRadius` alias above.
    case .wbSampleX, .wbSampleY, .wbAlgorithmVersion: return nil
    case .wbMethod, .wbSource, .highlightRecovery, .autoExposure, .look, .profile,
      .toneCurveMode, .hotPixelSuppression, .blackWhite, .lensProfileEnable,
      .demosaic, .autoLateralCa:
      return nil
    // Film-look id (epic #2683) — a free-form string, not a numeric
    // slider or a closed rawValue enum, so it has no key path here (like
    // the point tone curves below); captured/applied as `.string` in
    // `PresetAdjustments` below (#2720). (`film_strength` DOES have a
    // key path above — it is an ordinary numeric field.)
    case .filmLook: return nil
    // Imported LCP reference (#2435) — free-form string AND in raw-core's
    // `NON_COPYABLE_FIELDS`: it names the calibration for the lens one
    // specific frame was shot with, so a preset never captures or applies
    // it (the capture/apply switches below fall through to their defaults).
    case .lensProfile: return nil
    // Point curves (#366) — structured `ToneCurve` values, not scalars.
    // A preset `fields` map is flat (number | string | bool) on every
    // client, so curves are neither captured nor applied here; the web
    // preset layer skips them for the same reason. Point-curve presets
    // land with the curve editor (#367).
    case .toneCurveLuma, .toneCurveRed, .toneCurveGreen, .toneCurveBlue:
      return nil
    // Display-referred point curves (#2232) and secondary Oklab color
    // curves (#5041) — same structured-`ToneCurve` reasoning as above.
    case .displayToneCurveLuma, .displayToneCurveRed, .displayToneCurveGreen,
      .displayToneCurveBlue, .colorCurveHueVsHue, .colorCurveHueVsSat,
      .colorCurveHueVsLuma, .colorCurveLumaVsSat, .colorCurveSatVsSat,
      .colorCurveSatVsLuma:
      return nil
    // Manual geometry (#3410). The canonical field names stay flat; Swift
    // groups the seven under one nested value type (see `Perspective.swift`),
    // so the key paths reach through it.
    case .perspectiveVertical: return \.perspective.vertical
    case .perspectiveHorizontal: return \.perspective.horizontal
    case .perspectiveRotate: return \.perspective.rotate
    case .perspectiveScale: return \.perspective.scale
    case .perspectiveAspect: return \.perspective.aspect
    case .perspectiveX: return \.perspective.x
    case .perspectiveY: return \.perspective.y
    }
  }

  /// Canonical generated range for numeric schema fields.
  package var numericRange: ClosedRange<Double>? {
    switch self {
    case .temperature: return AdjustmentModel.temperatureRange
    case .tint: return AdjustmentModel.tintRange
    case .exposure: return AdjustmentModel.exposureRange
    case .contrast: return AdjustmentModel.contrastRange
    case .brightness: return AdjustmentModel.brightnessRange
    case .highlights: return AdjustmentModel.highlightsRange
    case .shadows: return AdjustmentModel.shadowsRange
    case .whites: return AdjustmentModel.whitesRange
    case .blacks: return AdjustmentModel.blacksRange
    case .parametricHighlights: return AdjustmentModel.parametricHighlightsRange
    case .parametricLights: return AdjustmentModel.parametricLightsRange
    case .parametricDarks: return AdjustmentModel.parametricDarksRange
    case .parametricShadows: return AdjustmentModel.parametricShadowsRange
    case .vibrance: return AdjustmentModel.vibranceRange
    case .saturation: return AdjustmentModel.saturationRange
    case .richness: return AdjustmentModel.richnessRange
    case .clarity: return AdjustmentModel.clarityRange
    case .texture: return AdjustmentModel.textureRange
    case .sharpenAmount: return AdjustmentModel.sharpenAmountRange
    case .sharpenRadius: return AdjustmentModel.sharpenRadiusRange
    case .sharpenDetail: return AdjustmentModel.sharpenDetailRange
    case .sharpenMasking: return AdjustmentModel.sharpenMaskingRange
    case .captureSharpeningAmount: return AdjustmentModel.captureSharpeningAmountRange
    case .captureSharpeningSigma: return AdjustmentModel.captureSharpeningSigmaRange
    case .nrLuminance: return AdjustmentModel.nrLuminanceRange
    case .nrColor: return AdjustmentModel.nrColorRange
    case .dehaze: return AdjustmentModel.dehazeRange
    case .vignetteAmount: return AdjustmentModel.vignetteAmountRange
    case .vignetteFeather: return AdjustmentModel.vignetteFeatherRange
    case .grainAmount: return AdjustmentModel.grainAmountRange
    case .grainSize: return AdjustmentModel.grainSizeRange
    case .grainRoughness: return AdjustmentModel.grainRoughnessRange
    case .splitToneShadowHue: return AdjustmentModel.splitToneShadowHueRange
    case .splitToneShadowSaturation: return AdjustmentModel.splitToneShadowSaturationRange
    case .splitToneHighlightHue: return AdjustmentModel.splitToneHighlightHueRange
    case .splitToneHighlightSaturation:
      return AdjustmentModel.splitToneHighlightSaturationRange
    case .splitToneBalance: return AdjustmentModel.splitToneBalanceRange
    // Color Grading (#275) — the rest of the panel beyond the five
    // `splitTone*` fields above.
    case .colorGradeShadowLuminance: return AdjustmentModel.colorGradeShadowLuminanceRange
    case .colorGradeMidtoneHue: return AdjustmentModel.colorGradeMidtoneHueRange
    case .colorGradeMidtoneSaturation: return AdjustmentModel.colorGradeMidtoneSaturationRange
    case .colorGradeMidtoneLuminance: return AdjustmentModel.colorGradeMidtoneLuminanceRange
    case .colorGradeHighlightLuminance: return AdjustmentModel.colorGradeHighlightLuminanceRange
    case .colorGradeGlobalHue: return AdjustmentModel.colorGradeGlobalHueRange
    case .colorGradeGlobalSaturation: return AdjustmentModel.colorGradeGlobalSaturationRange
    case .colorGradeGlobalLuminance: return AdjustmentModel.colorGradeGlobalLuminanceRange
    case .colorGradeBlending: return AdjustmentModel.colorGradeBlendingRange
    case .colorGradeShadowEdge: return AdjustmentModel.colorGradeShadowEdgeRange
    case .colorGradeHighlightEdge: return AdjustmentModel.colorGradeHighlightEdgeRange
    // HSL 8-band per-channel adjustments (#1112).
    case .hueAdjustmentRed: return AdjustmentModel.hueAdjustmentRedRange
    case .hueAdjustmentOrange: return AdjustmentModel.hueAdjustmentOrangeRange
    case .hueAdjustmentYellow: return AdjustmentModel.hueAdjustmentYellowRange
    case .hueAdjustmentGreen: return AdjustmentModel.hueAdjustmentGreenRange
    case .hueAdjustmentAqua: return AdjustmentModel.hueAdjustmentAquaRange
    case .hueAdjustmentBlue: return AdjustmentModel.hueAdjustmentBlueRange
    case .hueAdjustmentPurple: return AdjustmentModel.hueAdjustmentPurpleRange
    case .hueAdjustmentMagenta: return AdjustmentModel.hueAdjustmentMagentaRange
    case .saturationAdjustmentRed: return AdjustmentModel.saturationAdjustmentRedRange
    case .saturationAdjustmentOrange: return AdjustmentModel.saturationAdjustmentOrangeRange
    case .saturationAdjustmentYellow: return AdjustmentModel.saturationAdjustmentYellowRange
    case .saturationAdjustmentGreen: return AdjustmentModel.saturationAdjustmentGreenRange
    case .saturationAdjustmentAqua: return AdjustmentModel.saturationAdjustmentAquaRange
    case .saturationAdjustmentBlue: return AdjustmentModel.saturationAdjustmentBlueRange
    case .saturationAdjustmentPurple: return AdjustmentModel.saturationAdjustmentPurpleRange
    case .saturationAdjustmentMagenta: return AdjustmentModel.saturationAdjustmentMagentaRange
    case .luminanceAdjustmentRed: return AdjustmentModel.luminanceAdjustmentRedRange
    case .luminanceAdjustmentOrange: return AdjustmentModel.luminanceAdjustmentOrangeRange
    case .luminanceAdjustmentYellow: return AdjustmentModel.luminanceAdjustmentYellowRange
    case .luminanceAdjustmentGreen: return AdjustmentModel.luminanceAdjustmentGreenRange
    case .luminanceAdjustmentAqua: return AdjustmentModel.luminanceAdjustmentAquaRange
    case .luminanceAdjustmentBlue: return AdjustmentModel.luminanceAdjustmentBlueRange
    case .luminanceAdjustmentPurple: return AdjustmentModel.luminanceAdjustmentPurpleRange
    case .luminanceAdjustmentMagenta: return AdjustmentModel.luminanceAdjustmentMagentaRange
    // Black & white mix (#276) — eight gray-mixer weights.
    case .grayMixerRed: return AdjustmentModel.grayMixerRedRange
    case .grayMixerOrange: return AdjustmentModel.grayMixerOrangeRange
    case .grayMixerYellow: return AdjustmentModel.grayMixerYellowRange
    case .grayMixerGreen: return AdjustmentModel.grayMixerGreenRange
    case .grayMixerAqua: return AdjustmentModel.grayMixerAquaRange
    case .grayMixerBlue: return AdjustmentModel.grayMixerBlueRange
    case .grayMixerPurple: return AdjustmentModel.grayMixerPurpleRange
    case .grayMixerMagenta: return AdjustmentModel.grayMixerMagentaRange
    case .chromaPrefilter: return AdjustmentModel.chromaPrefilterRange
    case .deepDenoise: return AdjustmentModel.deepDenoiseRange
    // DNG lens corrections (#376) — 0..100 strengths; an out-of-range
    // preset value clamps rather than amplifying the vendor's warp.
    case .lensCorrectionDistortion: return AdjustmentModel.lensCorrectionDistortionRange
    case .lensCorrectionCa: return AdjustmentModel.lensCorrectionCaRange
    case .lensCorrectionVignetting: return AdjustmentModel.lensCorrectionVignettingRange
    // Profile-free defringe (#3411) — 0..20 amounts and 0..100 hue-band
    // edges on ACR's own defringe-hue axis; out-of-range preset values
    // clamp rather than selecting an impossible band.
    case .defringePurpleAmount: return AdjustmentModel.defringePurpleAmountRange
    case .defringePurpleHueLo: return AdjustmentModel.defringePurpleHueLoRange
    case .defringePurpleHueHi: return AdjustmentModel.defringePurpleHueHiRange
    case .defringeGreenAmount: return AdjustmentModel.defringeGreenAmountRange
    case .defringeGreenHueLo: return AdjustmentModel.defringeGreenHueLoRange
    case .defringeGreenHueHi: return AdjustmentModel.defringeGreenHueHiRange
    case .filmStrength: return AdjustmentModel.filmStrengthRange
    case .filmGrain: return AdjustmentModel.filmGrainRange
    // Manual geometry (#3410) — declared explicitly rather than left to the
    // catch-all so a pasted preset is CLAMPED to the canonical range; the
    // catch-all's `nil` would apply an out-of-range keystone unchecked.
    case .perspectiveVertical: return AdjustmentModel.perspectiveVerticalRange
    case .perspectiveHorizontal: return AdjustmentModel.perspectiveHorizontalRange
    case .perspectiveRotate: return AdjustmentModel.perspectiveRotateRange
    case .perspectiveScale: return AdjustmentModel.perspectiveScaleRange
    case .perspectiveAspect: return AdjustmentModel.perspectiveAspectRange
    case .perspectiveX: return AdjustmentModel.perspectiveXRange
    case .perspectiveY: return AdjustmentModel.perspectiveYRange
    default: return nil
    }
  }
}

// MARK: - PresetAdjustments

public enum PresetAdjustments {
  /// Capture the model's NON-DEFAULT schema fields as a sparse preset
  /// `fields` map (canonical snake_case keys). Enum fields record their
  /// raw string value; only fields the Swift model carries can ever be
  /// captured (matching the S5 sliders, which write the same fields).
  public static func captureFields(from model: AdjustmentModel) -> [String: PresetFieldValue] {
    let defaults = AdjustmentModel.default
    var fields: [String: PresetFieldValue] = [:]
    for field in AdjustmentModel.FieldName.allCases {
      if let keyPath = field.numericKeyPath {
        let value = model[keyPath: keyPath]
        if value != defaults[keyPath: keyPath] {
          fields[field.rawValue] = .number(value)
        }
        continue
      }
      switch field {
      case .highlightRecovery where model.highlightRecovery != defaults.highlightRecovery:
        fields[field.rawValue] = .string(model.highlightRecovery.rawValue)
      case .look where model.look != defaults.look:
        fields[field.rawValue] = .string(model.look.rawValue)
      case .profile where model.profile != defaults.profile:
        fields[field.rawValue] = .string(model.profile.rawValue)
      case .toneCurveMode where model.toneCurveMode != defaults.toneCurveMode:
        fields[field.rawValue] = .string(model.toneCurveMode.rawValue)
      case .wbSource where model.wbSource != defaults.wbSource:
        fields[field.rawValue] = .string(model.wbSource.rawValue)
      // Hot/dead-pixel suppression (#1106) — enum decode-product field.
      case .hotPixelSuppression
      where model.hotPixelSuppression != defaults.hotPixelSuppression:
        fields[field.rawValue] = .string(model.hotPixelSuppression.rawValue)
      case .demosaic where model.demosaic != defaults.demosaic:
        fields[field.rawValue] = .string(model.demosaic.rawValue)
      // Auto-exposure (#1387) — enum decode-product field.
      case .autoExposure where model.autoExposure != defaults.autoExposure:
        fields[field.rawValue] = .string(model.autoExposure.rawValue)
      // Black & white mix (#276) — enum toggle field.
      case .blackWhite where model.blackWhite != defaults.blackWhite:
        fields[field.rawValue] = .string(model.blackWhite.rawValue)
      // DNG lens corrections master switch (#376) — enum
      // decode-product field.
      case .lensProfileEnable where model.lensProfileEnable != defaults.lensProfileEnable:
        fields[field.rawValue] = .string(model.lensProfileEnable.rawValue)
      // Profile-free lateral CA (#3411) — enum decode-product field.
      case .autoLateralCa where model.autoLateralCa != defaults.autoLateralCa:
        fields[field.rawValue] = .string(model.autoLateralCa.rawValue)
      // Film-look id (#2720) — free-form string, not a closed enum;
      // same non-default capture gate as every other field here. The
      // default is the empty string ("no look"), so this only fires
      // for a genuinely selected look — matching web's
      // `capturePresetFields` (`preset-model.ts`).
      case .filmLook where model.filmLook != defaults.filmLook:
        fields[field.rawValue] = .string(model.filmLook)
      default:
        break
      }
    }
    return fields
  }

  /// Merge a sparse `fields` map into `model`. Returns the merged model
  /// plus how many fields were recognized and applied — zero means the
  /// preset had nothing this client understands (apply should no-op
  /// rather than push an empty undo entry).
  public static func merged(
    _ model: AdjustmentModel,
    applying fields: [String: PresetFieldValue]
  ) -> (model: AdjustmentModel, appliedFieldCount: Int) {
    var merged = model
    var applied = 0
    for (key, value) in fields {
      guard let field = AdjustmentModel.FieldName(rawValue: key) else {
        continue  // Unknown field (newer schema) — preserved, never applied.
      }
      if let keyPath = field.numericKeyPath {
        guard case .number(let raw) = value, raw.isFinite else { continue }
        let clamped = field.numericRange.map { min($0.upperBound, max($0.lowerBound, raw)) }
        merged[keyPath: keyPath] = clamped ?? raw
        applied += 1
        continue
      }
      // Enum-valued fields: apply only known variants (`film_look`
      // below is the one exception — free-form, so ANY string
      // applies). `wb_method` and `capture_sharpening_radius` remain
      // outside this bridge and fall through to `default`.
      guard case .string(let rawValue) = value else { continue }
      switch field {
      case .highlightRecovery:
        guard let mode = HighlightRecoveryMode(rawValue: rawValue) else { continue }
        merged.highlightRecovery = mode
        applied += 1
      case .look:
        guard let look = Look(rawValue: rawValue) else { continue }
        merged.look = look
        applied += 1
      case .profile:
        guard let profile = Profile(rawValue: rawValue) else { continue }
        merged.profile = profile
        applied += 1
      case .toneCurveMode:
        guard let mode = ToneCurveMode(rawValue: rawValue) else { continue }
        merged.toneCurveMode = mode
        applied += 1
      case .hotPixelSuppression:
        guard let mode = HotPixelSuppressionMode(rawValue: rawValue) else { continue }
        merged.hotPixelSuppression = mode
        applied += 1
      case .demosaic:
        guard let choice = DemosaicChoice(rawValue: rawValue) else { continue }
        merged.demosaic = choice
        applied += 1
      case .autoExposure:
        guard let mode = AutoExposureMode(rawValue: rawValue) else { continue }
        merged.autoExposure = mode
        applied += 1
      case .blackWhite:
        guard let mode = BlackWhiteMode(rawValue: rawValue) else { continue }
        merged.blackWhite = mode
        applied += 1
      case .lensProfileEnable:
        guard let mode = LensProfileEnable(rawValue: rawValue) else { continue }
        merged.lensProfileEnable = mode
        applied += 1
      case .autoLateralCa:
        guard let mode = AutoLateralCa(rawValue: rawValue) else { continue }
        merged.autoLateralCa = mode
        applied += 1
      // Film-look id (#2720) — free-form string: ANY value applies,
      // including the empty string, which is the canonical
      // "no look" / explicit-clear value (mirrors web's
      // `FREE_FORM_STRING_FIELDS` / the API's `allowsEmptyString`).
      // Unlike every other case here there is no rawValue-membership
      // guard, because there is no fixed variant list to check
      // against — an id the film catalog doesn't recognise still
      // applies and resolves to identity at render time
      // (`FilmLutStore`), matching the XMP parser's `papp:FilmLook`.
      case .filmLook:
        merged.filmLook = rawValue
        applied += 1
      case .wbSource:
        guard let source = WbSource(rawValue: rawValue) else { continue }
        merged.wbSource = source
        applied += 1
      default:
        continue
      }
    }
    // A preset can transfer a WB pair/source, never the destination's
    // previous sample point. Ignore invalid numeric values just as the
    // apply loop does, so an inert preset preserves genuine provenance.
    let authoredPair = ["temperature", "tint"].contains { key in
      guard case .number(let value) = fields[key] else { return false }
      return value.isFinite
    }
    let authoredSource: WbSource? = {
      guard case .string(let value) = fields["wb_source"] else { return nil }
      return WbSource(rawValue: value)
    }()
    if authoredPair || authoredSource != nil {
      merged.whiteBalancePreset = .custom
      merged.wbSource = authoredSource ?? .preset
      merged.wbSampleX = 0
      merged.wbSampleY = 0
      merged.wbAlgorithmVersion = 0
    }
    return (merged, applied)
  }
}
