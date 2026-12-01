// mask-equality.ts — fast structural equality for local adjustments (#4416).
//
// Replaces `JSON.stringify` over large dab arrays during brush painting so that
// pointermove events evaluate identity in nanoseconds rather than serializing
// thousands of dabs into strings on every frame.

import type {
  BitmapMask,
  BrushMask,
  LinearMask,
  LocalAdjustment,
  LocalMask,
  MaskComponent,
  MaskGroup,
  MaskPoint,
  PartialAdjustments,
  RadialMask,
  RangeRefinement,
} from '../../models/local-adjustment';

function isSameAdjustments(a: PartialAdjustments, b: PartialAdjustments): boolean {
  if (a === b) return true;
  const aKeys = Object.keys(a) as Array<keyof PartialAdjustments>;
  const bKeys = Object.keys(b) as Array<keyof PartialAdjustments>;
  if (aKeys.length !== bKeys.length) return false;
  for (const k of aKeys) {
    if (a[k] !== b[k]) return false;
  }
  return true;
}

const RANGE_FIELDS = [
  'kind',
  'hueDeg',
  'hueHalfWidthDeg',
  'chromaMin',
  'lMin',
  'lMax',
  'feather',
] as const satisfies ReadonlyArray<keyof RangeRefinement>;

function isSameRange(a?: RangeRefinement, b?: RangeRefinement): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  return RANGE_FIELDS.every((field) => a[field] === b[field]);
}

function isSamePoint(a: MaskPoint, b: MaskPoint): boolean {
  return a.x === b.x && a.y === b.y;
}

function isSameBrush(a: BrushMask, b: BrushMask): boolean {
  return (
    a.rasterId === b.rasterId &&
    a.digest === b.digest &&
    a.dabs.length === b.dabs.length &&
    (a.dabs === b.dabs || a.digest !== '' || a.dabs.length === 0)
  );
}

function isSameLinear(a: LinearMask, b: LinearMask): boolean {
  return isSamePoint(a.start, b.start) && isSamePoint(a.end, b.end) && a.feather === b.feather;
}

function isSameRadial(a: RadialMask, b: RadialMask): boolean {
  return (
    isSamePoint(a.center, b.center) &&
    isSamePoint(a.radii, b.radii) &&
    a.angle === b.angle &&
    a.feather === b.feather &&
    a.invert === b.invert
  );
}

function isSameComponent(a: MaskComponent, b: MaskComponent): boolean {
  return a.combine === b.combine && a.invert === b.invert && isSameMask(a.mask, b.mask);
}

function isSameGroup(a: MaskGroup, b: MaskGroup): boolean {
  return (
    a.opacity === b.opacity &&
    a.invert === b.invert &&
    a.components.length === b.components.length &&
    a.components.every((component, index) => isSameComponent(component, b.components[index]))
  );
}

function isSameMask(a: LocalMask, b: LocalMask): boolean {
  if (a === b) return true;
  if (a.kind !== b.kind) return false;
  switch (a.kind) {
    case 'brush':
      return isSameBrush(a, b as BrushMask);
    case 'linear':
      return isSameLinear(a, b as LinearMask);
    case 'radial':
      return isSameRadial(a, b as RadialMask);
    case 'bitmap':
      return a.rasterId === (b as BitmapMask).rasterId;
    case 'everywhere':
      return true;
    case 'group':
      return isSameGroup(a, b as MaskGroup);
  }
}

/** Fast structural equality for one layer — avoiding JSON.stringify on brush dab arrays (#4416). */
export function isSameLayer(a: LocalAdjustment, b: LocalAdjustment): boolean {
  if (a === b) return true;
  if (a.xmpGroupSlot !== b.xmpGroupSlot) return false;
  if (!isSameAdjustments(a.adjustments, b.adjustments)) return false;
  if (!isSameRange(a.range, b.range)) return false;
  return isSameMask(a.mask, b.mask);
}
