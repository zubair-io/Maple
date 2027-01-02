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
  return plan.lines.slice(lineEndingAfter(plan, top), lineStartingFrom(plan, bottom));
}

/** The first photo in a line that ends below `y`. This and `photoStartingFrom`
 * run on every frame, so they allocate nothing. */
export function photoEndingAfter(plan: GridPlan, y: number): number {
  return photoFrom(plan, lineEndingAfter(plan, y));
}

/** The first photo in a line that starts at `y` or below it. */
export function photoStartingFrom(plan: GridPlan, y: number): number {
  return photoFrom(plan, lineStartingFrom(plan, y));
}

function photoFrom({ lines, photos }: GridPlan, line: number): number {
  for (let at = line; at < lines.length; at++) {
    for (const piece of lines[at].pieces) if (piece.kind === 'photo') return piece.id;
  }
  return photos.length;
}

function lineEndingAfter({ lines }: GridPlan, y: number): number {
  let low = 0;
  let high = lines.length;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (lines[middle].bottom > y) high = middle;
    else low = middle + 1;
  }
  return low;
}

function lineStartingFrom({ lines }: GridPlan, y: number): number {
  let low = 0;
  let high = lines.length;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (lines[middle].top >= y) high = middle;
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
