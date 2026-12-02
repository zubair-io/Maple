// Value math shared by the scrub controls (mui-living-slider, mui-drag-bar —
// unified-component-catalog.md §2.1). The rules mirror Apple's
// `MuiLivingSliderMath` so the two platforms step, mark and format a value
// the same way. Not part of the public API surface apart from the feedback
// type (see ../public-api.ts).

/** A moment a host may want to mark, for example with a haptic: the value
 * crossed its default (`notch`), reached an end of the range (`limit`), or
 * was reset or entered fine mode (`selection`). */
export type MuiSliderFeedback = 'notch' | 'limit' | 'selection';

/** Fraction of the normal sensitivity a drag has in fine mode. */
export const FINE_MODE_SENSITIVITY = 0.25;
/** How long a press must hold still before a drag turns fine. */
export const FINE_MODE_HOLD_MS = 500;

export function clampToRange(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

/** Keyboard precision follows the width of the range: hundredths for a range
 * up to 10 wide, 50 for a range 5000 wide or more, and 1 otherwise. */
export function scrubKeyboardStep(min: number, max: number): number {
  const width = max - min;
  if (width <= 10) return 0.01;
  if (width >= 5000) return 50;
  return 1;
}

/** Ignores arithmetic residue without hiding a real adjustment. */
export function isScrubModified(
  value: number,
  defaultValue: number,
  min: number,
  max: number,
): boolean {
  return Math.abs(value - defaultValue) > scrubKeyboardStep(min, max) * 0.000001;
}

/** What a move from `from` to `to` should feel like, if anything: arriving at
 * an end of the range, else crossing the default. */
export function scrubFeedback(
  from: number,
  to: number,
  min: number,
  max: number,
  defaultValue: number,
): MuiSliderFeedback | null {
  if (to === from) return null;
  if (to === min || to === max) return 'limit';
  const crossed =
    (from < defaultValue && to >= defaultValue) || (from > defaultValue && to <= defaultValue);
  return crossed ? 'notch' : null;
}

/** The readout for `value` over `[min, max]`: whole numbers for a range wider
 * than 10 and two decimals otherwise, signed, with a plain "0" for a value
 * that would round to zero. */
export function formatScrubValue(value: number, min: number, max: number): string {
  const decimals = max - min > 10 ? 0 : 2;
  const magnitude = Math.abs(value);
  if (decimals === 0 ? magnitude <= 0.5 : magnitude < 0.005) return '0';
  return `${value > 0 ? '+' : ''}${value.toFixed(decimals)}`;
}
