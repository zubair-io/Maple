// Cuts a crop out of a whole photo the way the core does
// (`raw-core/src/stages/crop/mod.rs`): a quarter turn cuts the rectangle and
// then turns the cut; any other angle turns the photo about its own middle and
// then cuts.

import { isCropRectValid, isIdentityCrop, type Crop } from '../../models/adjustment-model';

/** The core's `EXACT_ANGLE_EPS`, in degrees. */
const EXACT_ANGLE_EPS = 0.01;

export interface CropCut {
  /** Size of the result, in the photo's pixels. */
  readonly width: number;
  readonly height: number;
  /** Clockwise, in degrees. */
  readonly angle: number;
  /** The point of the photo the turn is about, and where it lands in the result. */
  readonly pivot: { readonly x: number; readonly y: number };
  readonly lands: { readonly x: number; readonly y: number };
}

/** The quarter turn `angle` counts as, or null for a free angle. */
function quarterTurn(angle: number): number | null {
  const wrapped = ((angle % 360) + 360) % 360;
  const nearest = Math.round(wrapped / 90) * 90;
  return Math.abs(wrapped - nearest) <= EXACT_ANGLE_EPS ? nearest % 360 : null;
}

/** One axis of the core's `rect_in_pixels`: whole pixels, never fewer than one. */
function span(from: number, to: number, size: number): { at: number; length: number } {
  const at = Math.min(Math.round(from * size), size - 1);
  return { at, length: Math.min(Math.max(Math.round(to * size), at + 1), size) - at };
}

export function cropCut(crop: Crop | null, width: number, height: number): CropCut {
  const wanted = crop && !isIdentityCrop(crop) ? crop : null;
  const rect =
    wanted && isCropRectValid(wanted) ? wanted : { left: 0, top: 0, right: 1, bottom: 1 };
  const x = span(rect.left, rect.right, width);
  const y = span(rect.top, rect.bottom, height);
  const turn = quarterTurn(wanted?.angle ?? 0);
  if (turn === null) {
    return {
      width: x.length,
      height: y.length,
      angle: wanted!.angle,
      pivot: { x: width / 2, y: height / 2 },
      lands: { x: width / 2 - x.at, y: height / 2 - y.at },
    };
  }
  const [cutW, cutH] = turn % 180 ? [y.length, x.length] : [x.length, y.length];
  return {
    width: cutW,
    height: cutH,
    angle: turn,
    pivot: { x: x.at + x.length / 2, y: y.at + y.length / 2 },
    lands: { x: cutW / 2, y: cutH / 2 },
  };
}
