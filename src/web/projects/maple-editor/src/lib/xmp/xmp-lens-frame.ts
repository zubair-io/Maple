import { isIdentityCrop, type AdjustmentModel } from '../models/adjustment-model';
import { attrOf } from './xmp-dom-utils';
import type { PassthroughBucket } from './xmp.types';

/**
 * `papp:LensFrameVersion` (#6836): the framing of a lens-corrected picture.
 * `1` keeps the sensor's frame, whose corrected edges can repeat; `2` zooms in
 * just enough to hide them. Mirrors raw-core's `LensFrame`.
 */
export const LENS_FRAME_VERSION_KEY = 'papp:LensFrameVersion';

/** Edits raw-core places on the picture that this editor only carries through. */
const PLACED_PASSTHROUGH_LISTS = new Set(['papp:InpaintRemovals', 'papp:LocalAdjustments']);

function placesEdits(model: Partial<AdjustmentModel>, passthrough?: PassthroughBucket): boolean {
  return (
    (model.crop !== undefined && !isIdentityCrop(model.crop)) ||
    (model.localAdjustments ?? []).length > 0 ||
    (model.retouchSpots ?? []).length > 0 ||
    (passthrough?.unknownAttributes ?? []).some(
      ({ name, value }) => PLACED_PASSTHROUGH_LISTS.has(name) && value.trim() !== '[]',
    )
  );
}

/**
 * Maple stamps every sidecar with placed edits, so an unstamped one that has
 * some was placed on the sensor's frame. The flag is always explicit so that
 * merging a reread over an in-memory model clears a stale one.
 */
export function markLegacyLensFrame(
  model: Partial<AdjustmentModel>,
  passthrough: PassthroughBucket,
  description: Element,
  sawMapleNamespace: boolean,
): void {
  const stamp = attrOf(description, [LENS_FRAME_VERSION_KEY]);
  model.lensFrameLegacy =
    stamp === '1' || (!stamp && sawMapleNamespace && placesEdits(model, passthrough));
}

export function lensFrameParts(
  model: Partial<AdjustmentModel>,
  passthrough?: PassthroughBucket,
): string[] {
  if (model.lensFrameLegacy) return [`${LENS_FRAME_VERSION_KEY}="1"`];
  return placesEdits(model, passthrough) ? [`${LENS_FRAME_VERSION_KEY}="2"`] : [];
}
