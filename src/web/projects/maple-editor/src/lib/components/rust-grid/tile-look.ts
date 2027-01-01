const FAINT_PERCENT = 45;

/** How Rust draws one photo, in the bits `TileLook::from_bits` reads. */
export function tileLook({ isFaint, isFramed }: { isFaint: boolean; isFramed: boolean }): number {
  return ((isFaint ? FAINT_PERCENT : 100) * 2 ** 25 + (isFramed ? 2 ** 24 : 0)) >>> 0;
}
