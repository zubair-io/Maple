import type { Asset } from '../../models/asset';
import type { GridFolderItem } from '../../models/folder';
import type { DayLabel, GridItem, GridRow } from '../asset-grid/grid-rows';

export interface Place {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

export type GridPiece =
  | { readonly kind: 'folder'; readonly folder: GridFolderItem }
  | { readonly kind: 'photo'; readonly id: number; readonly asset: Asset }
  | { readonly kind: 'day'; readonly day: DayLabel; readonly beside: boolean }
  | { readonly kind: 'filter-empty' };

/** Something the grid shows, and where: from the top of the grid, and from
 * the left of the room its rows fill. */
export type PlacedPiece = GridPiece & { readonly key: string; readonly place: Place };

interface Line {
  readonly top: number;
  readonly bottom: number;
  readonly pieces: readonly PlacedPiece[];
}

export interface GridPlan {
  readonly lines: readonly Line[];
  readonly photos: readonly Asset[];
  /** Each photo's x, y, width and height, with y from the end of the head. */
  readonly rects: Float32Array;
  /** The height of what stands above the photos at every zoom: the folders. */
  readonly head: number;
  readonly height: number;
}

/** The rows as places on a page, for the grid that draws the photos and for
 * the elements that go over and between them. */
export function gridPlan(
  rows: readonly GridRow[],
  widthOf: (item: GridItem, row: GridRow) => number,
): GridPlan {
  const photos: Asset[] = [];
  const lines: Line[] = [];
  const rects: number[] = [];
  const firstPhotoRow = rows.findIndex((row) => row.kind === 'images' || row.kind === 'day');
  const head = heightOf(firstPhotoRow < 0 ? rows : rows.slice(0, firstPhotoRow));
  let top = 0;
  rows.forEach((row, index) => {
    const pieces: PlacedPiece[] = [];
    const gutter = row.gutter ?? 0;
    if (row.day) {
      const beside = gutter > 0;
      const width = beside ? gutter : 0;
      const place = { x: 0, y: top, width, height: row.height };
      const key = `day:${row.day.name}:${row.day.detail}:${index}`;
      pieces.push({ kind: 'day', key, day: row.day, beside, place });
    }
    if (row.kind === 'filter-empty') {
      const place = { x: 0, y: top, width: 0, height: row.height };
      pieces.push({ kind: 'filter-empty', key: 'filter-empty', place });
    }
    let x = gutter;
    for (const item of row.items) {
      const place = { x, y: top, width: widthOf(item, row), height: row.height };
      x += place.width + row.gap;
      if (item.kind === 'folder') {
        pieces.push({ kind: 'folder', key: item.folder.id, folder: item.folder, place });
        continue;
      }
      pieces.push({
        kind: 'photo',
        key: item.asset.id,
        id: photos.length,
        asset: item.asset,
        place,
      });
      photos.push(item.asset);
      rects.push(place.x, top - head, place.width, place.height);
    }
    const bottom = top + row.height + row.spacingBelow;
    lines.push({ top, bottom, pieces });
    top = bottom;
  });
  return { lines, photos, rects: new Float32Array(rects), head, height: top };
}

function heightOf(rows: readonly GridRow[]): number {
  return rows.reduce((sum, row) => sum + row.height + row.spacingBelow, 0);
}

/** The lines that `top` to `bottom` touches. */
export function linesBetween(plan: GridPlan, top: number, bottom: number): readonly Line[] {
  const first = firstWhere(plan.lines.length, (i) => plan.lines[i].bottom > top);
  const end = firstWhere(plan.lines.length, (i) => plan.lines[i].top >= bottom);
  return plan.lines.slice(first, end);
}

/** The first photo that `top` to `bottom` touches, and the one after the last. */
export function photosBetween(plan: GridPlan, top: number, bottom: number): [number, number] {
  const ids = linesBetween(plan, top, bottom).flatMap((line) =>
    line.pieces.flatMap((piece) => (piece.kind === 'photo' ? [piece.id] : [])),
  );
  return ids.length ? [ids[0], ids[ids.length - 1] + 1] : [0, 0];
}

/** The first index that `matches`, when all after it do too; else `count`. */
function firstWhere(count: number, matches: (index: number) => boolean): number {
  let low = 0;
  let high = count;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (matches(middle)) high = middle;
    else low = middle + 1;
  }
  return low;
}

/** Photos in the order to load them: on screen, a screenful ahead, then a
 * screenful behind, nearest first. */
export function wantedPhotos(
  photos: readonly Asset[],
  first: number,
  end: number,
): readonly Asset[] {
  const count = end - first;
  return [
    ...photos.slice(first, Math.min(photos.length, end + count)),
    ...photos.slice(Math.max(0, first - count), first).reverse(),
  ];
}
