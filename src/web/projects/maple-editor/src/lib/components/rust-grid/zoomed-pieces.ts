import { GridPlan, PlacedPiece, linesBetween } from './grid-plan';
import type { RustGrid } from './rust-grid-wasm';

/** What shows from `top` to `bottom` of a grid that is zoomed away from its
 * plan: the folders stay, the photos are where Rust put them, and there are no
 * headings. `origin` is where the plan starts in Rust's page. */
export function zoomedPieces(
  grid: Pick<RustGrid, 'rect' | 'shownFirst'>,
  plan: GridPlan,
  { top, bottom }: { top: number; bottom: number },
  origin: { x: number; y: number },
): readonly PlacedPiece[] {
  const placeOf = (id: number) => {
    const rect = id >= 0 && id < plan.photos.length ? grid.rect(id) : undefined;
    if (!rect) return undefined;
    return { x: rect[0] - origin.x, y: rect[1] - origin.y, width: rect[2], height: rect[3] };
  };
  const photos: PlacedPiece[] = [];
  const add = (id: number): boolean => {
    const place = placeOf(id);
    if (!place || place.y >= bottom || place.y + place.height <= top) return false;
    const asset = plan.photos[id];
    photos.push({ kind: 'photo', key: asset.id, id, asset, place });
    return true;
  };
  const first = grid.shownFirst;
  for (let id = first - 1; add(id); id--);
  photos.reverse();
  for (let id = first; add(id); id++);
  const others = linesBetween(plan, top, bottom)
    .flatMap((line) => line.pieces)
    .filter((piece) => piece.kind === 'folder' || piece.kind === 'filter-empty');
  return [...others, ...photos];
}
