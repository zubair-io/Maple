import type { Asset } from '../../models/asset';
import type { GridFolderItem } from '../../models/folder';

export type GridItem = { kind: 'folder'; folder: GridFolderItem } | { kind: 'image'; asset: Asset };

/** "sat 7" over "March · 2 · 1 pick". */
export interface DayLabel {
  name: string;
  detail: string;
}

/** One rendered grid row: folder tiles, justified photos, a day's name on a
 * narrow grid, or the filter's empty state. */
export interface GridRow {
  kind: 'folders' | 'images' | 'day' | 'filter-empty';
  items: GridItem[];
  height: number;
  /** Space between tiles in this row, in px. */
  gap: number;
  /** Space below this row, in px. It sits inside the row's box, so the row
   * heights the scroll strategy reads are the rendered ones (#3103). */
  spacingBelow: number;
  /** Width kept free before the first tile, where a day's name goes. */
  gutter?: number;
  day?: DayLabel;
  /** Folder tiles share the row's width instead of keeping their own. */
  tileWidth?: number;
}

/** Folder tile geometry, matching the Windows template (180×64, 4px apart). */
export const FOLDER_TILE_WIDTH = 180;
export const FOLDER_TILE_HEIGHT = 64;
const FOLDER_TILE_GAP = 4;
/** Gap between the folder section and the first photo row. */
const FOLDER_SECTION_GAP = 12;
const IMAGE_GAP = 3;
/** Tall enough for the empty state's icon, title, two-line message and button. */
export const FILTER_EMPTY_ROW_HEIGHT = 220;

export const FILTER_EMPTY_ROW: GridRow = {
  kind: 'filter-empty',
  items: [],
  height: FILTER_EMPTY_ROW_HEIGHT,
  gap: 0,
  spacingBelow: 0,
};

export interface FolderTileLayout {
  perRow: number;
  gap: number;
  sectionGap: number;
  tileWidth?: number;
}

/** Folders first (Finder-style), in their own fixed-tile rows (#3099). */
export function folderRows(
  folders: readonly GridFolderItem[],
  { perRow, gap, sectionGap, tileWidth }: FolderTileLayout,
): GridRow[] {
  const count = Math.ceil(folders.length / perRow);
  return Array.from({ length: count }, (_, i) => ({
    kind: 'folders',
    items: folders
      .slice(i * perRow, (i + 1) * perRow)
      .map<GridItem>((folder) => ({ kind: 'folder', folder })),
    height: FOLDER_TILE_HEIGHT,
    gap,
    spacingBelow: i === count - 1 ? sectionGap : gap,
    ...(tileWidth ? { tileWidth } : {}),
  }));
}

/** The folder tiles and one unbroken run of justified photos. */
export function stripRows(
  folders: readonly GridFolderItem[],
  assets: readonly Asset[],
  width: number,
  targetHeight: number,
): GridRow[] {
  const rows = folderRows(folders, {
    perRow: Math.max(
      1,
      Math.floor((width - 6 + FOLDER_TILE_GAP) / (FOLDER_TILE_WIDTH + FOLDER_TILE_GAP)),
    ),
    gap: FOLDER_TILE_GAP,
    sectionGap: FOLDER_SECTION_GAP,
  });
  const imageRow = (items: GridItem[], height: number): GridRow => ({
    kind: 'images',
    items,
    height,
    gap: IMAGE_GAP,
    spacingBelow: IMAGE_GAP,
  });
  let row: GridItem[] = [];
  let rowAr = 0;

  for (const asset of assets) {
    row.push({ kind: 'image', asset });
    rowAr += asset.aspectRatio;
    const rowWidth = rowAr * targetHeight + (row.length - 1) * IMAGE_GAP;
    if (rowWidth >= width * 0.92) {
      const available = width - (row.length - 1) * IMAGE_GAP - 6;
      rows.push(imageRow([...row], Math.min(targetHeight * 1.4, available / rowAr)));
      row = [];
      rowAr = 0;
    }
  }

  if (row.length) {
    const available = width - (row.length - 1) * IMAGE_GAP - 6;
    rows.push(imageRow(row, Math.max(Math.min(targetHeight, available / rowAr), 40)));
  }
  return rows;
}
