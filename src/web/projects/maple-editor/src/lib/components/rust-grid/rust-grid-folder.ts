import { MAPLE_UI_COLORS } from '@maple-ui';

export interface FolderTileColors {
  readonly surface: string;
  readonly primary: string;
  readonly text: string;
}

/** Reads the folder tile colours from the theme variables in effect at `host`. */
export function folderTileColors(host: Element): FolderTileColors {
  const style = getComputedStyle(host);
  const read = (name: string, fallback: string): string =>
    style.getPropertyValue(name).trim() || fallback;
  return {
    surface: read('--color-surface', MAPLE_UI_COLORS.surface),
    primary: read('--color-primary', MAPLE_UI_COLORS.primary),
    text: read('--color-text-main', MAPLE_UI_COLORS.textMain),
  };
}

let sharedCanvas: HTMLCanvasElement | undefined;

/** The design size of `maple-folder-tile`, in CSS pixels. */
const TILE_WIDTH = 180;
const SIDE_PADDING = 14;
const ICON_SIZE = 24;
const ICON_GAP = 10;
const FONT_SIZE = 13;
/** The `folder` glyph from the maple-ui icon registry, on its 16-unit grid. */
const FOLDER_GLYPH = new Path2D(
  'M2 5a1 1 0 011-1h3l1.5 1.5H13a1 1 0 011 1V12a1 1 0 01-1 1H3a1 1 0 01-1-1V5z',
);

/**
 * `maple-folder-tile` as RGBA bytes for one `cell` × `cell` atlas slot: the
 * tile fills the top `rows` (the grid samples only those), folder outline on
 * the left and the name on one line beside it.
 */
export function folderTilePixels(
  name: string,
  cell: number,
  rows: number,
  colors: FolderTileColors,
): Uint8Array {
  sharedCanvas ??= document.createElement('canvas');
  const canvas = sharedCanvas;
  if (canvas.width !== cell) canvas.width = cell;
  if (canvas.height !== cell) canvas.height = cell;
  const context = canvas.getContext('2d', { willReadFrequently: true });
  if (!context) throw new Error('no 2D context for the folder tile');
  const scale = cell / TILE_WIDTH;
  context.setTransform(1, 0, 0, 1, 0, 0);
  context.clearRect(0, 0, cell, cell);
  context.fillStyle = colors.surface;
  context.fillRect(0, 0, cell, rows);
  context.setTransform(scale, 0, 0, scale, 0, 0);
  const middle = rows / scale / 2;
  drawFolderGlyph(context, SIDE_PADDING, middle - ICON_SIZE / 2, colors.primary);
  context.font = `${FONT_SIZE}px Lato, system-ui, sans-serif`;
  context.fillStyle = colors.text;
  context.textBaseline = 'middle';
  const textLeft = SIDE_PADDING + ICON_SIZE + ICON_GAP;
  context.fillText(
    ellipsize(context, name, TILE_WIDTH - textLeft - SIDE_PADDING),
    textLeft,
    middle,
  );
  return new Uint8Array(context.getImageData(0, 0, cell, cell).data.buffer);
}

function drawFolderGlyph(
  context: CanvasRenderingContext2D,
  left: number,
  top: number,
  color: string,
): void {
  context.save();
  context.translate(left, top);
  context.scale(ICON_SIZE / 16, ICON_SIZE / 16);
  context.strokeStyle = color;
  context.lineWidth = 1.5;
  context.lineCap = 'round';
  context.lineJoin = 'round';
  context.stroke(FOLDER_GLYPH);
  context.restore();
}

/** The name cut to `maxWidth` with a trailing ellipsis, as the tile's `truncate` text does. */
function ellipsize(context: CanvasRenderingContext2D, name: string, maxWidth: number): string {
  const fits = (text: string): boolean => context.measureText(text).width <= maxWidth;
  if (fits(name)) return name;
  const chars = [...name];
  const keep = chars.findIndex((_, index) => !fits(`${chars.slice(0, index + 1).join('')}…`));
  return `${chars.slice(0, Math.max(0, keep)).join('').trimEnd()}…`;
}
