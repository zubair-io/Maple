import type { PartialWhiteBalance } from './partial-white-balance';
// AdjustmentModel — per-asset develop settings.
//
// The field shape and canonical defaults are GENERATED from
// `raw_core::types::ADJUSTMENT_SCHEMA` via `tools/codegen.sh` (#118).
// This shim re-exports the generated types and adds web-only fields that
// aren't part of the canonical Rust schema yet — `whiteBalancePreset` is
// the TS-side preset selector and stays hand-written until the Rust
// `WhiteBalancePreset` enum is promoted into the canonical schema (#119).
// `Crop` is also hand-written here because it's a nested struct rather than
// a flat slider — see `raw-core::types::adjustment::schema` for the design
// note that excludes it from `ADJUSTMENT_SCHEMA`. `ToneCurve` follows the
// same generated-fields / hand-written-type split (#366): the generated
// module declares the four `toneCurve*` members and their identity
// defaults and imports the interface back from here.

import {
  GeneratedAdjustmentModel,
  defaultGeneratedAdjustmentModel,
} from '../generated/adjustment-model.generated';

export type { GeneratedAdjustmentModel } from '../generated/adjustment-model.generated';
export type { HighlightRecoveryMode } from '../generated/adjustment-model.generated';
export type { BlackWhiteMode } from '../generated/adjustment-model.generated';
export type { ToneCurveMode } from '../generated/adjustment-model.generated';
export { defaultGeneratedAdjustmentModel } from '../generated/adjustment-model.generated';
// Ranges live in the sibling generated file (#2683 — split out to keep both
// generated files well under the file-size budget as the schema grows).
export { ADJUSTMENT_RANGES } from '../generated/adjustment-tables.generated';
export type {
  BitmapMask,
  BitmapRecipe,
  EverywhereMask,
  GeometricMask,
  LinearMask,
  LocalAdjustment,
  LocalMask,
  LeafMask,
  MaskCombine,
  MaskComponent,
  MaskGroup,
  MaskPoint,
  PartialAdjustments,
  RadialMask,
} from './local-adjustment';
export { isEmptyPartialAdjustments, isGeometricMask } from './local-adjustment';
import type { LocalAdjustment } from './local-adjustment';

export type { RetouchKind, RetouchPoint, RetouchSpot } from './retouch-spot';
export {
  isEffectiveRetouchSpot,
  isSameRetouchSpot,
  makeRetouchSpot,
  RETOUCH_DEFAULT_FEATHER,
  RETOUCH_DEFAULT_RADIUS,
} from './retouch-spot';
import type { RetouchSpot } from './retouch-spot';

import type { WhiteBalancePreset } from '../generated/white-balance-presets.generated';
export type { WhiteBalancePreset } from '../generated/white-balance-presets.generated';

/**
 * A single control point on a {@link ToneCurve}: `[x, y]` in the curve
 * editor's `[0, 1]` × `[0, 1]` authoring domain. A tuple, mirroring
 * `raw_core::types::ToneCurvePoint = (f32, f32)`.
 */
export type ToneCurvePoint = [number, number];

/**
 * A user-authored point curve (#273). Mirror of
 * `raw_core::types::ToneCurve`. Control points are sorted by `x` at use
 * time — neither this type nor the raw-core original assumes input order.
 *
 * **The empty curve is identity**: it short-circuits the evaluator to a
 * pass-through, which is what keeps a default model bit-identical to the
 * pre-tone-curve pipeline output on every platform.
 *
 * The `[0, 255]` PV2012 XMP encoding is applied at the sidecar boundary
 * (#365), never on this type. Hand-written here rather than generated
 * because a nested value type is not something the flat `ADJUSTMENT_SCHEMA`
 * table can describe; the generated module carries the four `toneCurve*`
 * FIELDS and imports this interface for their type (#366).
 */
export interface ToneCurve {
  points: ToneCurvePoint[];
}

export function defaultToneCurve(): ToneCurve {
  return { points: [] };
}

export function isIdentityToneCurve(c: ToneCurve): boolean {
  return c.points.length === 0;
}

/**
 * Geometry (crop + straighten) per spec § 3.12 / ticket #277. Mirror of
 * `raw_core::types::Crop`. Coordinates are normalised to [0, 1] against
 * the display-oriented image dimensions (post-EXIF orientation).
 *
 * Identity is the full frame at zero rotation; serialisation omits the
 * whole `crs:Crop*` group + `crs:HasCrop` marker in that case (spec § 01
 * invariant 3). `angle` is in degrees, positive = clockwise (reference-renderer convention).
 */
export interface Crop {
  top: number;
  left: number;
  bottom: number;
  right: number;
  angle: number;
}

export const CROP_IDENTITY: Crop = Object.freeze({
  top: 0,
  left: 0,
  bottom: 1,
  right: 1,
  angle: 0,
});

export function defaultCrop(): Crop {
  return { ...CROP_IDENTITY };
}

export function isIdentityCrop(c: Crop): boolean {
  return c.top === 0 && c.left === 0 && c.bottom === 1 && c.right === 1 && c.angle === 0;
}

export function isCropRectValid(c: Crop): boolean {
  return (
    c.top >= 0 &&
    c.top <= 1 &&
    c.left >= 0 &&
    c.left <= 1 &&
    c.bottom >= 0 &&
    c.bottom <= 1 &&
    c.right >= 0 &&
    c.right <= 1 &&
    c.right > c.left &&
    c.bottom > c.top
  );
}

/**
 * Per-asset develop settings. Extends the generated raw-core shape with the
 * web-only `whiteBalancePreset` selector and the nested `crop` group.
 */
export interface AdjustmentModel extends GeneratedAdjustmentModel {
  whiteBalancePreset: WhiteBalancePreset;
  crop: Crop;
  /**
   * Masked, per-region edits (#280/#358) — a hand-written mirror of
   * `raw_core::types::LocalAdjustment`, permanently outside codegen because
   * it is a nested list rather than a flat slider (see
   * `local-adjustment.ts`). Empty is the default; the sidecar writer emits
   * the `crs:GradientBasedCorrections` / `crs:CircularGradientBasedCorrections`
   * containers only for a non-empty stack.
   */
  localAdjustments: LocalAdjustment[];
  /**
   * Clone / heal repair spots (#3409) — a hand-written mirror of
   * `raw_core::types::retouch`, outside codegen for the same reason
   * `localAdjustments` is (see `retouch-spot.ts`). A **decode-product**
   * edit: changing the list re-develops rather than re-running the per-tick
   * chain, so it is a `DECODE_INPUT_KEYS` member in `edit-transaction.ts`.
   * Empty is the default; the sidecar writer emits the `crs:RetouchAreas`
   * container only for a non-empty list.
   */
  retouchSpots: RetouchSpot[];
  /**
   * `true` when the list was read without
   * `papp:RetouchFrameVersion` from a Maple sidecar (#4473): it may be another
   * host's decode-frame list, so it is written back unstamped and a spot edit
   * adopts it as upright by clearing this flag.
   */
  retouchFrameLegacy: boolean;
  /**
   * `true` when the crop, masks or spots were placed on the sensor's frame
   * (#6836), so the picture keeps that framing until it is reset. Parse-state.
   */
  lensFrameLegacy: boolean;
  /**
   * WB slider-scale version of this model's temperature/tint
   * (#1780/#1875/#1893/#1894). `1` = pre-#1756 scale (post-DCP CAT16,
   * 6500 K identity) — raw-core converts on use; `5` = the Robertson
   * isotherm mapping (`wb-dng-temperature.ts`) that reproduces exactly
   * what ACR displays on its own sliders (current). Complete V2–V4 pairs
   * normalize jointly to V5 on parse. Partial imports keep their original
   * coordinates and scale in partialWhiteBalance until camera hydration;
   * unrelated saves preserve those original fields and scale. V1 values
   * retain their scale and resolve in raw-core. Fresh models author in V5.
   * Internal parse-state (like
   * raw-core's `wb_scale_version`) — not part of the generated codegen
   * schema.
   */
  wbScaleVersion: number;
  /** Partial imported axis intent; internal state, never a new XMP attribute (#3434). */
  partialWhiteBalance: PartialWhiteBalance | null;
}

export function defaultAdjustmentModel(): AdjustmentModel {
  return {
    ...defaultGeneratedAdjustmentModel(),
    whiteBalancePreset: 'As Shot',
    crop: defaultCrop(),
    localAdjustments: [],
    retouchSpots: [],
    retouchFrameLegacy: false,
    lensFrameLegacy: false,
    wbScaleVersion: 5,
    partialWhiteBalance: null,
  };
}

/** Structural guard so the nested curve fields are recognised without a
 *  hand-kept key list that could drift from the generated schema (#366).
 *  Exported for the other model-walking call sites (the GPU live fast-path
 *  gate), which must not reference-compare a curve either. */
export function isToneCurveValue(v: unknown): v is ToneCurve {
  return typeof v === 'object' && v !== null && Array.isArray((v as ToneCurve).points);
}

export function isDefaultAdjustment(m: AdjustmentModel): boolean {
  const d = defaultAdjustmentModel();
  // `crop` is a nested object; compare by deep value before falling back to
  // strict-equality on the flat scalar fields.
  if (!isIdentityCrop(m.crop)) return false;
  return (Object.keys(d) as Array<keyof AdjustmentModel>).every((k) => {
    if (k === 'crop') return true;
    // A layer stack is a nested list (#358): default is the empty stack.
    if (k === 'localAdjustments') return m.localAdjustments.length === 0;
    // Repair spots (#3409) are a nested list too: default is no spots.
    if (k === 'retouchSpots') return m.retouchSpots.length === 0;
    // Point curves (#366) are nested objects too: strict equality would
    // report every model as edited. Default is the identity (empty) curve.
    if (isToneCurveValue(d[k])) {
      const value = m[k];
      return isToneCurveValue(value) && isIdentityToneCurve(value);
    }
    // Parse-state, not an adjustment (#1780): a pristine pre-#1756 sidecar
    // parses to wbScaleVersion 1 with every slider at default — that must
    // not read as "has edits".
    if (k === 'wbScaleVersion' || k === 'lensFrameLegacy') return true;
    return m[k] === d[k];
  });
}
