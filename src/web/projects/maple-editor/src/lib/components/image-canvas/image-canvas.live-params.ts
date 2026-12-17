// image-canvas.live-params.ts — the GPU live-session fast-path gate (#1914).
//
// The persistent `WebLiveSession` has two re-render entry points:
//   - `render_with_params(params)` — the hot path: it applies a flat array of 20
//     scalar sliders onto a CLONE of the cached, stripped develop prefix, skipping
//     XML parsing (#1038).
//   - `render(xmp)` — the full path: it parses the whole model and re-develops when
//     the prefix changed.
//
// The catch: the stripped prefix (raw-wasm `gpu_render/model.rs stripped_prefix_model`)
// ZEROES every GPU-chain slider the fast path can't carry — HSL, split-tone,
// parametric tone, sharpen, and noise-reduction — and FREEZES the kept-prefix fields
// (profile, capture sharpening, decode pre-filters, crop, …) at whatever the session
// opened with. So `render_with_params` silently drops any of those edits: they never
// appear on the live canvas until the session reopens.
//
// `canUseLiveFastPath` decides, per tick, whether the fast path can faithfully
// reproduce the model. When it can't, the caller sends no params and the worker
// routes through the full `render(xmp)` path instead (which re-develops only when the
// prefix actually changed, so the cost is a small XML parse — not a re-develop — for
// the common "creative edit + scalar drag" case).

import {
  type AdjustmentModel,
  defaultAdjustmentModel,
  isIdentityCrop,
  isIdentityToneCurve,
  isToneCurveValue,
} from '../../models/adjustment-model';

// Computed ONCE at module load (never per render tick): the canonical default model
// and the list of fields the fast path CANNOT carry. Excluded from that list are the
// 20 scalar params it packs, `whiteBalancePreset` (a UI label ridden by
// temperature/tint), `crop` and the four `toneCurve*` point curves (nested
// objects, compared structurally below),
// `wbScaleVersion` (parse-state, not an edit), and `sharpenAmount`/`nrColor` (checked
// explicitly against the prefix's zero, since their defaults are non-zero).
const DEFAULT_MODEL = defaultAdjustmentModel();
const FAST_PATH_OR_SPECIAL_KEYS = new Set<keyof AdjustmentModel>([
  'exposure',
  'brightness',
  'contrast',
  'highlights',
  'shadows',
  'whites',
  'blacks',
  'vibrance',
  'saturation',
  'richness',
  'temperature',
  'tint',
  'clarity',
  'texture',
  'dehaze',
  'vignetteAmount',
  'vignetteFeather',
  'grainAmount',
  'grainSize',
  'grainRoughness',
  'whiteBalancePreset',
  'crop',
  'localAdjustments',
  'retouchSpots',
  'wbScaleVersion',
  'partialWhiteBalance',
  'wbSource',
  'wbSampleX',
  'wbSampleY',
  'wbAlgorithmVersion',
  'sharpenAmount',
  'nrColor',
]);
const SCHEMA_KEYS = Object.keys(DEFAULT_MODEL) as (keyof AdjustmentModel)[];
// Point curves (#366) are nested objects like `crop`: reference equality would
// report every model as edited, so they get their own structural check below.
const TONE_CURVE_KEYS = SCHEMA_KEYS.filter((k) => isToneCurveValue(DEFAULT_MODEL[k]));
const NON_FAST_PATH_KEYS = SCHEMA_KEYS.filter(
  (k) => !FAST_PATH_OR_SPECIAL_KEYS.has(k) && !isToneCurveValue(DEFAULT_MODEL[k]),
);

/** The scalar ABI authors both axes; XMP preserves As-Shot, absent axes and scales.
 * A resolved name-only Auto import renders as its numeric pair (#4669). */
function canUseScalarWhiteBalance(model: AdjustmentModel): boolean {
  return (
    (!model.partialWhiteBalance || !!model.partialWhiteBalance.resolved) &&
    model.wbScaleVersion === 5 &&
    !!model.whiteBalancePreset &&
    model.whiteBalancePreset !== 'As Shot'
  );
}

/**
 * Whether the 20-scalar fast path (`WebLiveSession::render_with_params`) can
 * faithfully render `model`, or whether it must route through the full
 * `render(xmp)` path (#1914).
 *
 * The fast path applies its scalars onto the stripped develop prefix, which zeroes
 * the GPU-chain sliders it can't carry. Two of those — `sharpenAmount` and `nrColor`
 * — have NON-zero defaults (40 and 25), so the prefix's zero differs from a default
 * model: the fast path faithfully reproduces the model only when both are already at
 * the prefix's zero. Every other non-scalar field must be at its default; a
 * kept-prefix field that's merely non-default (HSL, profile, capture sharpening,
 * decode pre-filters, crop, …) is frozen at the open baseline, so — to never risk a
 * dropped or stale edit — it too routes through the (still cheap, no re-develop)
 * full path.
 *
 * Runs on every GPU render tick, so it must not allocate (the CLAUDE.md render-loop
 * invariant): the default model and the key list are module-level constants, and the
 * body only reads fields. Iterating the default model's OWN keys still means a NEW
 * slider added to the schema is covered automatically — it routes to the full path
 * rather than being silently dropped, so this class of bug can't recur.
 */
function hasOnlyDefaultNonScalarFields(model: AdjustmentModel): boolean {
  // `crop` is a nested object — compare structurally; a non-identity crop can't ride
  // the fast path.
  if (!isIdentityCrop(model.crop)) return false;
  // A local-adjustment layer stack (#358) is a nested list the 20-scalar
  // params can't carry; a non-empty stack routes to the full `render(xmp)`
  // path, where raw-core parses the masks straight from the sidecar text.
  if (model.localAdjustments.length !== 0) return false;
  // Repair spots (#3409) are baked into the DECODE product, so the resident
  // session's already-developed base carries them — a non-empty list routes
  // to the full `render(xmp)` path so the prefix comparison re-develops when
  // the spot list moves.
  if (model.retouchSpots.length !== 0) return false;
  // Point curves (#366) are nested too. An identity (empty) curve is not an edit;
  // an authored one is a prefix field the fast path would freeze, so it routes to
  // the full path.
  for (const k of TONE_CURVE_KEYS) {
    const curve = model[k];
    if (!isToneCurveValue(curve) || !isIdentityToneCurve(curve)) return false;
  }
  // Every other non-scalar field must equal its default.
  for (const k of NON_FAST_PATH_KEYS) {
    if (model[k] !== DEFAULT_MODEL[k]) return false;
  }
  return true;
}

export function canUseLiveFastPath(
  model: AdjustmentModel,
  prefixModel?: AdjustmentModel | null,
): boolean {
  if (!canUseScalarWhiteBalance(model)) return false;
  // The two prefix-zeroed chain sliders whose defaults are non-zero — the fast path
  // renders them at 0 regardless, so it's only faithful when the model wants 0.
  if (model.sharpenAmount !== 0 || model.nrColor !== 0) return false;
  if (!hasOnlyDefaultNonScalarFields(model)) return false;
  // #4736: when the caller supplies the session's uploaded prefix model, a prefix
  // field reverted to default must still route through `render(xmp)` until the
  // session re-develops back to the default prefix.
  if (
    prefixModel !== undefined &&
    (prefixModel === null || !hasOnlyDefaultNonScalarFields(prefixModel))
  ) {
    return false;
  }
  return true;
}

/**
 * Build the flat 20-scalar parameter array `WebLiveSession::render_with_params`
 * consumes (the field order is the wasm ABI contract — keep it in lockstep with
 * `render_with_params`). Only called once `canUseLiveFastPath(model)` is true.
 *
 * Both white-balance axes are authored by this ABI. The fast-path gate routes
 * As-Shot, partial imports and legacy scales through XMP instead (#3434).
 */
export function buildLiveParams(model: AdjustmentModel): Float32Array {
  const params = new Float32Array(20);
  params[0] = model.exposure;
  params[1] = model.brightness;
  params[2] = model.contrast;
  params[3] = model.highlights;
  params[4] = model.shadows;
  params[5] = model.whites;
  params[6] = model.blacks;
  params[7] = model.vibrance;
  params[8] = model.saturation;
  params[9] = model.temperature;
  params[10] = model.tint;
  params[11] = model.clarity;
  params[12] = model.texture;
  params[13] = model.dehaze;
  params[14] = model.vignetteAmount;
  params[15] = model.vignetteFeather;
  params[16] = model.grainAmount;
  params[17] = model.grainSize;
  params[18] = model.grainRoughness;
  params[19] = model.richness;
  return params;
}
