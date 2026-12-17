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

/** A folder tile at `cell` × `cell`: the folder glyph over its name, as RGBA bytes for the atlas. */
export function folderTilePixels(name: string, cell: number, colors: FolderTileColors): Uint8Array {
  sharedCanvas ??= document.createElement('canvas');
  const canvas = sharedCanvas;
  if (canvas.width !== cell) canvas.width = cell;
  if (canvas.height !== cell) canvas.height = cell;
  const context = canvas.getContext('2d', { willReadFrequently: true });
  if (!context) throw new Error('no 2D context for the folder tile');
  context.fillStyle = colors.surface;
  context.fillRect(0, 0, cell, cell);
  drawFolderGlyph(context, cell / 2, cell * 0.4, cell * 0.3, colors.primary);
  const fontSize = Math.round(cell * 0.075);
  context.font = `${fontSize}px Lato, system-ui, sans-serif`;
  context.fillStyle = colors.text;
  context.textAlign = 'center';
  context.textBaseline = 'top';
  wrapName(context, name, cell * 0.84).forEach((line, index) =>
    context.fillText(line, cell / 2, cell * 0.64 + index * fontSize * 1.25),
  );
  return new Uint8Array(context.getImageData(0, 0, cell, cell).data.buffer);
}

function drawFolderGlyph(
  context: CanvasRenderingContext2D,
  centreX: number,
  centreY: number,
  width: number,
  color: string,
): void {
  const height = width * 0.75;
  const left = centreX - width / 2;
  const top = centreY - height / 2;
  const radius = width * 0.06;
  context.fillStyle = color;
  context.beginPath();
  context.roundRect(left, top, width * 0.42, height * 0.3, radius);
  context.roundRect(left, top + height * 0.14, width, height * 0.86, radius);
  context.fill();
}

/** The name on at most two lines, the second ending in an ellipsis when it does not fit. */
function wrapName(context: CanvasRenderingContext2D, name: string, maxWidth: number): string[] {
  const fits = (text: string): boolean => context.measureText(text).width <= maxWidth;
  if (fits(name)) return [name];
  const breakAt = [...name].findIndex((_, index) => !fits(name.slice(0, index + 1)));
  const spaceBefore = name.lastIndexOf(' ', breakAt);
  const split = spaceBefore > 0 ? spaceBefore : breakAt;
  return [name.slice(0, split).trimEnd(), ellipsize(name.slice(split).trimStart(), fits)];
}

function ellipsize(text: string, fits: (text: string) => boolean): string {
  if (fits(text)) return text;
  const chars = [...text];
  const keep = chars.findIndex((_, index) => !fits(`${chars.slice(0, index + 1).join('')}…`));
  return `${chars.slice(0, Math.max(0, keep)).join('').trimEnd()}…`;
}
