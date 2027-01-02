import { LOOK_FRAME_BIT, LOOK_OPACITY_BIT } from '../../generated/grid-contract.generated';

const FAINT_PERCENT = 45;

/** How Rust draws one photo, in the bits `TileLook::from_bits` reads. */
export function tileLook({ isFaint, isFramed }: { isFaint: boolean; isFramed: boolean }): number {
  return (
    ((isFaint ? FAINT_PERCENT : 100) * 2 ** LOOK_OPACITY_BIT +
      (isFramed ? 2 ** LOOK_FRAME_BIT : 0)) >>>
    0
  );
}
