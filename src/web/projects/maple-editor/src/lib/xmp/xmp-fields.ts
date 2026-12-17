// xmp-fields.ts — bidirectional field mapping table for AdjustmentModel ↔ XMP crs: attributes.
//
// Each entry describes one XMP attribute:
//   xmpKey       — the XML attribute name as written in the sidecar (e.g. 'crs:Exposure2012')
//   modelKey     — the AdjustmentModel property it maps to
//   serialize    — converts the model value to a string for the XML attribute
//   parse        — converts the XML attribute string to a model value
//   defaultValue — the "unset" sentinel; fields matching the default are omitted on write

import type { AdjustmentModel, WhiteBalancePreset } from '../models/adjustment-model';
import { defaultAdjustmentModel } from '../models/adjustment-model';

/**
 * Bidirectional mapping for a single XMP attribute. `K` is the key in
 * `AdjustmentModel`; the serializer/parser/default are tied to its value type,
 * so every entry in `ADJUSTMENT_FIELDS` is statically type-checked.
 */
export interface XmpFieldMapping<K extends keyof AdjustmentModel = keyof AdjustmentModel> {
  xmpKey: string;
  modelKey: K;
  serialize: (value: AdjustmentModel[K]) => string;
  parse: (str: string) => AdjustmentModel[K];
  defaultValue: (m: AdjustmentModel) => AdjustmentModel[K];
}

/** Keys whose values are numeric adjustment sliders (all fields except the WB preset). */
export type NumericAdjustmentKey = {
  [K in keyof AdjustmentModel]: AdjustmentModel[K] extends number ? K : never;
}[keyof AdjustmentModel];

/**
 * Canonical numeric wire codec (`docs/xmp-canonical-format.md` § "Number
 * formatting"): integers bare, non-integers rounded to two decimals with
 * trailing zeros dropped. Exported because the nested point tone curves
 * (#365) encode their control-point coordinates with the same codec even
 * though they are element text rather than attribute values.
 */
export const numericSerializer = (v: number): string => {
  if (Number.isInteger(v)) return String(v);
  const rounded = Math.round(v * 100) / 100;
  return rounded.toString();
};

// `Number(s)` accepts the literal strings "Infinity"/"-Infinity" and only
// rejects genuinely non-numeric text (returning `NaN`) — it does not reject
// non-finite results. Every call site in this codebase already treats a
// `NaN` parse as "field absent / fall back to the model default" (the same
// path a missing attribute takes — see `walkAdjustmentAttributes` and
// `applyLegacyAliases` in `xmp-adjustment-walk.ts`), so folding
// `Infinity`/`-Infinity` into that same `NaN` sentinel here is what makes a
// hand-edited or corrupted sidecar attribute like `crs:Exposure2012="Infinity"`
// fall back to the default instead of poisoning the model with a
// non-finite value. Mirrors `raw-core`'s and Swift's rejection of
// non-finite numeric XMP values (docs/xmp-canonical-format.md § "The four
// readers deliberately disagree on unknown values", #3186).
const numericParser = (s: string): number => {
  const n = Number(s);
  return Number.isFinite(n) ? n : NaN;
};

// Canonical defaults, read once. The write-omit sentinel for every numeric
// field is its model default — sourcing it here rather than hand-typing each
// one keeps the omit-on-write set in lockstep with the generated raw-core
// schema (`defaultAdjustmentModel()` extends `defaultGeneratedAdjustmentModel()`).
//
// These sentinels had drifted: `crs:Sharpness` / `crs:SharpenRadius` carried
// hand-typed 0 / 0.5 while the real defaults are 40 / 1.0. Because a value
// equal to the sentinel is omitted on write and an absent attribute reads back
// as the model default, a user's Sharpen Amount = 0 was dropped on save and
// silently restored to 40 on the next load. Deriving the sentinel from the
// model default fixes the round-trip and prevents the class of bug (#953).
const DEFAULTS = defaultAdjustmentModel();

/**
 * Build a numeric `crs:`/`papp:` field. serialize/parse are the shared numeric
 * codecs; the write-omit sentinel is the canonical model default for `modelKey`.
 */
function numericField(
  xmpKey: string,
  modelKey: NumericAdjustmentKey,
): XmpFieldMapping<NumericAdjustmentKey> {
  return {
    xmpKey,
    modelKey,
    serialize: numericSerializer,
    parse: numericParser,
    defaultValue: () => DEFAULTS[modelKey],
  };
}

export const ADJUSTMENT_FIELDS: XmpFieldMapping<NumericAdjustmentKey>[] = [
  numericField('crs:Temperature', 'temperature'),
  numericField('crs:Tint', 'tint'),
  numericField('crs:Exposure2012', 'exposure'),
  // Brightness — scene-linear midtone-band gain (#1102, tone/zoom design
  // § 4.1). Maple-proprietary `papp:` key: the ACR `crs:Brightness` key is
  // process-version-2010 with different semantics (default +50, removed in
  // PV2012) and is deliberately NOT parsed — reusing it would corrupt
  // Lightroom interop. Mirrors the Rust (`xmp/mod.rs`) and Swift
  // (`XMPSerialization.swift`) writers.
  numericField('papp:Brightness', 'brightness'),
  numericField('crs:Contrast2012', 'contrast'),
  numericField('crs:Highlights2012', 'highlights'),
  numericField('crs:Shadows2012', 'shadows'),
  numericField('crs:Whites2012', 'whites'),
  numericField('crs:Blacks2012', 'blacks'),
  // Parametric tone-curve region sliders (#365) — Lightroom-compatible
  // PV2012 keys, authored by the tone-curve widget (#1540). Mirrors the
  // Rust (`xmp/mod.rs`) and Swift (`XMPSerialization+Attrs.swift`) writers.
  numericField('crs:ParametricHighlights', 'parametricHighlights'),
  numericField('crs:ParametricLights', 'parametricLights'),
  numericField('crs:ParametricDarks', 'parametricDarks'),
  numericField('crs:ParametricShadows', 'parametricShadows'),
  // ACR's parametric split-point keys (defaults 25/50/75, #2320). The
  // curve builder does not yet consume these fields (#3152) — they are
  // round-tripped here so a Lightroom/ACR sidecar with moved split points
  // no longer silently loses them on save.
  numericField('crs:ParametricShadowSplit', 'parametricShadowSplit'),
  numericField('crs:ParametricMidtoneSplit', 'parametricMidtoneSplit'),
  numericField('crs:ParametricHighlightSplit', 'parametricHighlightSplit'),
  numericField('crs:Vibrance', 'vibrance'),
  numericField('crs:Saturation', 'saturation'),
  {
    ...numericField('papp:Richness', 'richness'),
    // Swift and Rust round ties away from zero. JS Math.round alone rounds −0.125 to −0.12.
    serialize: (v) => String((Math.sign(v) * Math.round(Math.abs(v) * 100)) / 100),
  },
  numericField('crs:Clarity2012', 'clarity'),
  numericField('crs:Texture', 'texture'),
  numericField('crs:Dehaze', 'dehaze'),
  numericField('crs:Sharpness', 'sharpenAmount'),
  numericField('crs:SharpenRadius', 'sharpenRadius'),
  numericField('crs:SharpenDetail', 'sharpenDetail'),
  numericField('crs:SharpenEdgeMasking', 'sharpenMasking'),
  // Capture sharpening (Maple-proprietary Richardson-Lucy deconvolution).
  // The reference renderer has no equivalent; lives under the `papp:` namespace.
  numericField('papp:CaptureSharpeningAmount', 'captureSharpeningAmount'),
  // Canonical capture-sharpening sigma key (#456). Legacy
  // `papp:CaptureSharpeningRadius` lives in `LEGACY_READ_ALIASES` below —
  // older sidecars still parse, but writers emit Sigma exclusively (#464).
  numericField('papp:CaptureSharpeningSigma', 'captureSharpeningSigma'),
  numericField('crs:LuminanceSmoothing', 'nrLuminance'),
  numericField('crs:ColorNoiseReduction', 'nrColor'),
  // Decode-time chroma pre-filter (#1104, tone/zoom design § 3.1).
  // Maple-proprietary `papp:` key — there is no ACR equivalent (ACR's
  // ColorNoiseReduction maps onto the late-chain `nrColor` NLM above;
  // this stage runs inside the Rust decode product). Mirrors the Rust
  // (`xmp/mod.rs`) and Swift (`XMPSerialization.swift`) writers.
  numericField('papp:ChromaPrefilter', 'chromaPrefilter'),
  // BM3D deep denoise (#1105, tone/zoom design § 3.2). Maple-proprietary
  // `papp:` key; input-referred stage inside the Rust decode product.
  // Mirrors the Rust (`xmp/mod.rs`) and Swift (`XMPSerialization.swift`)
  // writers.
  numericField('papp:DeepDenoise', 'deepDenoise'),
  // ---- S5 effects fields (ticket #643) ----
  // Vignette, Grain, Split toning. Identity-stub scalars wired through
  // to the model + XMP so the editor pills aren't "Coming soon" and the
  // user's adjustments round-trip across sessions. Pipeline math is a
  // follow-up. Lightroom-compatible `crs:` keys per Adobe XMP spec so
  // sidecars interchange with Lightroom for these tools.
  numericField('crs:PostCropVignetteAmount', 'vignetteAmount'),
  numericField('crs:PostCropVignetteFeather', 'vignetteFeather'),
  numericField('crs:GrainAmount', 'grainAmount'),
  numericField('crs:GrainSize', 'grainSize'),
  // Lightroom names the third grain control "Frequency"; raw-core /
  // Maple-side surfaces it as `grainRoughness` (S5 spec § 3.13).
  numericField('crs:GrainFrequency', 'grainRoughness'),
  numericField('crs:SplitToningShadowHue', 'splitToneShadowHue'),
  numericField('crs:SplitToningShadowSaturation', 'splitToneShadowSaturation'),
  numericField('crs:SplitToningHighlightHue', 'splitToneHighlightHue'),
  numericField('crs:SplitToningHighlightSaturation', 'splitToneHighlightSaturation'),
  numericField('crs:SplitToningBalance', 'splitToneBalance'),
  // ---- Colour grading, the rest of the panel (ticket #275) ----
  // ACR's Color Grading panel writes the shadow/highlight hue+saturation
  // pairs and the balance to the `crs:SplitToning*` keys above, and
  // namespaces the midtone zone, the per-zone luminance offsets and the
  // global wheel under `crs:ColorGrade*`. Maple follows that layout
  // exactly, so sidecars interchange with Lightroom both ways.
  numericField('crs:ColorGradeShadowLum', 'colorGradeShadowLuminance'),
  numericField('crs:ColorGradeMidtoneHue', 'colorGradeMidtoneHue'),
  numericField('crs:ColorGradeMidtoneSat', 'colorGradeMidtoneSaturation'),
  numericField('crs:ColorGradeMidtoneLum', 'colorGradeMidtoneLuminance'),
  numericField('crs:ColorGradeHighlightLum', 'colorGradeHighlightLuminance'),
  numericField('crs:ColorGradeGlobalHue', 'colorGradeGlobalHue'),
  numericField('crs:ColorGradeGlobalSat', 'colorGradeGlobalSaturation'),
  numericField('crs:ColorGradeGlobalLum', 'colorGradeGlobalLuminance'),
  numericField('papp:ColorGradeBlending', 'colorGradeBlending'),
  numericField('papp:ColorGradeShadowEdge', 'colorGradeShadowEdge'),
  numericField('papp:ColorGradeHighlightEdge', 'colorGradeHighlightEdge'),
  // ---- HSL 8-band per-channel fields (ticket #1112) ----
  // Scene-linear Oklab, normalized raised-cosine partition; range -100..+100.
  // ACR-compatible crs: keys for sidecar interchange.
  numericField('crs:HueAdjustmentRed', 'hueAdjustmentRed'),
  numericField('crs:HueAdjustmentOrange', 'hueAdjustmentOrange'),
  numericField('crs:HueAdjustmentYellow', 'hueAdjustmentYellow'),
  numericField('crs:HueAdjustmentGreen', 'hueAdjustmentGreen'),
  numericField('crs:HueAdjustmentAqua', 'hueAdjustmentAqua'),
  numericField('crs:HueAdjustmentBlue', 'hueAdjustmentBlue'),
  numericField('crs:HueAdjustmentPurple', 'hueAdjustmentPurple'),
  numericField('crs:HueAdjustmentMagenta', 'hueAdjustmentMagenta'),
  numericField('crs:SaturationAdjustmentRed', 'saturationAdjustmentRed'),
  numericField('crs:SaturationAdjustmentOrange', 'saturationAdjustmentOrange'),
  numericField('crs:SaturationAdjustmentYellow', 'saturationAdjustmentYellow'),
  numericField('crs:SaturationAdjustmentGreen', 'saturationAdjustmentGreen'),
  numericField('crs:SaturationAdjustmentAqua', 'saturationAdjustmentAqua'),
  numericField('crs:SaturationAdjustmentBlue', 'saturationAdjustmentBlue'),
  numericField('crs:SaturationAdjustmentPurple', 'saturationAdjustmentPurple'),
  numericField('crs:SaturationAdjustmentMagenta', 'saturationAdjustmentMagenta'),
  numericField('crs:LuminanceAdjustmentRed', 'luminanceAdjustmentRed'),
  numericField('crs:LuminanceAdjustmentOrange', 'luminanceAdjustmentOrange'),
  numericField('crs:LuminanceAdjustmentYellow', 'luminanceAdjustmentYellow'),
  numericField('crs:LuminanceAdjustmentGreen', 'luminanceAdjustmentGreen'),
  numericField('crs:LuminanceAdjustmentAqua', 'luminanceAdjustmentAqua'),
  numericField('crs:LuminanceAdjustmentBlue', 'luminanceAdjustmentBlue'),
  numericField('crs:LuminanceAdjustmentPurple', 'luminanceAdjustmentPurple'),
  numericField('crs:LuminanceAdjustmentMagenta', 'luminanceAdjustmentMagenta'),
  // ---- B&W gray-mixer 8-band fields (ticket #276) ----
  // Scene-linear Oklab, same 8 hue-band partition as the HSL fields above;
  // range -100..+100. Drive luminance per band when `crs:ConvertToGrayscale`
  // is "True" (the toggle field itself is enum-serialized separately in
  // XmpSerializerService, mirroring the other `crs:`/`papp:` enum fields —
  // it doesn't fit the numeric-field shape here). ACR-compatible crs: keys.
  numericField('crs:GrayMixerRed', 'grayMixerRed'),
  numericField('crs:GrayMixerOrange', 'grayMixerOrange'),
  numericField('crs:GrayMixerYellow', 'grayMixerYellow'),
  numericField('crs:GrayMixerGreen', 'grayMixerGreen'),
  numericField('crs:GrayMixerAqua', 'grayMixerAqua'),
  numericField('crs:GrayMixerBlue', 'grayMixerBlue'),
  numericField('crs:GrayMixerPurple', 'grayMixerPurple'),
  numericField('crs:GrayMixerMagenta', 'grayMixerMagenta'),
  // ---- DNG lens corrections (#376) ----
  // Per-family strength for the corrections a DNG carries in its
  // OpcodeList3, as a percentage of the vendor's authored correction.
  // ACR-compatible `crs:` keys; the master `crs:LensProfileEnable` switch
  // is an enum and is handled alongside the other enum modes in the
  // parser / serializer. Mirrors the Rust (`xmp/mod.rs`) and Swift
  // (`XMPSerialization+Attrs.swift`) writers.
  numericField('crs:LensProfileDistortionScale', 'lensCorrectionDistortion'),
  numericField('crs:LensProfileChromaticAberrationScale', 'lensCorrectionCa'),
  numericField('crs:LensProfileVignettingScale', 'lensCorrectionVignetting'),
  // Manual geometry (#3410) — Adobe's own `crs:Perspective*` keys, read and
  // written unrescaled so a Lightroom-authored keystone survives a Maple
  // round-trip. The omit-on-default sentinel comes from the generated model
  // defaults like every other entry here, which is what lets
  // `perspectiveScale`'s non-zero 100 be omitted correctly without a
  // hand-typed literal (the #953 class of bug).
  numericField('crs:PerspectiveVertical', 'perspectiveVertical'),
  numericField('crs:PerspectiveHorizontal', 'perspectiveHorizontal'),
  numericField('crs:PerspectiveRotate', 'perspectiveRotate'),
  numericField('crs:PerspectiveScale', 'perspectiveScale'),
  numericField('crs:PerspectiveAspect', 'perspectiveAspect'),
  numericField('crs:PerspectiveX', 'perspectiveX'),
  numericField('crs:PerspectiveY', 'perspectiveY'),
  // ---- Profile-free defringe (#3411) ----
  // ACR's six Defringe controls. Amounts are 0..20 (0 = off); the hue
  // bands are positions on ACR's own 0..100 defringe-hue axis and carry
  // non-zero defaults (30/70 purple, 40/60 green), so omit-on-default
  // suppresses them for the common "just raised an amount" case. The
  // `crs:AutoLateralCA` checkbox is an enum and rides the enum block in
  // the parser / serializer alongside `crs:LensProfileEnable`.
  numericField('crs:DefringePurpleAmount', 'defringePurpleAmount'),
  numericField('crs:DefringePurpleHueLo', 'defringePurpleHueLo'),
  numericField('crs:DefringePurpleHueHi', 'defringePurpleHueHi'),
  numericField('crs:DefringeGreenAmount', 'defringeGreenAmount'),
  numericField('crs:DefringeGreenHueLo', 'defringeGreenHueLo'),
  numericField('crs:DefringeGreenHueHi', 'defringeGreenHueHi'),
  // ---- Film emulation (epic #2683) ----
  // Strength is a plain 0..100 numeric field, default 100 (full strength),
  // so it rides the shared numeric-field table like any other slider — omit-
  // on-default suppresses `papp:FilmStrength` for the common "just picked a
  // look, never touched the mix slider" case. `filmLook` (the catalog id
  // string) is NOT a numeric field — it's serialized/parsed alongside
  // `papp:Profile` in `XmpSerializerService`/`XmpParserService` instead.
  numericField('papp:FilmStrength', 'filmStrength'),
  numericField('papp:FilmGrain', 'filmGrain'),
  // White-balance provenance detail (#2434). `papp:WbSource` is an enum
  // attribute (xmp-enum-attrs.ts); the sample point and algorithm version
  // are plain numerics, omitted at their zero defaults like every other
  // papp: numeric. The point additionally travels ONLY with a sampled
  // source — `XmpSerializerService` gates it, mirroring raw-core and Swift.
  numericField('papp:WbSampleX', 'wbSampleX'),
  numericField('papp:WbSampleY', 'wbSampleY'),
  numericField('papp:WbAlgorithmVersion', 'wbAlgorithmVersion'),
];

/** WhiteBalance preset — serialized as a string attribute, not a number. */
export const WB_PRESET_FIELD = {
  xmpKey: 'crs:WhiteBalance',
  modelKey: 'whiteBalancePreset' as keyof AdjustmentModel,
};

/**
 * Read-only legacy aliases. Each entry maps a deprecated XMP key to the
 * current canonical model field — the parser consults this table for keys
 * not found in `ADJUSTMENT_FIELDS`, and the serializer never reads it.
 *
 * Currently only `papp:CaptureSharpeningRadius` → `captureSharpeningSigma`
 * (PR #463 renamed the field; #464 retired the write path). Sigma always
 * wins when both keys are present — the canonical entry in
 * `ADJUSTMENT_FIELDS` is applied first by the parser; the legacy alias
 * only fires when sigma is absent.
 */
export const LEGACY_READ_ALIASES: ReadonlyArray<XmpFieldMapping<NumericAdjustmentKey>> = [
  numericField('papp:CaptureSharpeningRadius', 'captureSharpeningSigma'),
];
