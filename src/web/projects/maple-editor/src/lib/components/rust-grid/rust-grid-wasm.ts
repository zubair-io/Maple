// The Rust browse grid (maple-surfaces-web, #6598): Maple's grid layout,
// tile loading and drawing from `maple-surfaces`, on WebGPU with a WebGL2
// fallback. It is an unthreaded module like the canvas zoom model, loaded on
// the main thread only when the Rust grid setting is on.

import { GRID_WASM_GLUE_URL, GRID_WASM_URL } from '../../raw-pipeline/wasm-asset-url';

/** The grid as `maple-surfaces-web` exports it. Ids are item indexes; `-1`
 * means none. */
export interface RustGrid {
  readonly backend: string;
  readonly cell: number;
  setItems(folders: number, photos: number): void;
  folderRows(): number;
  resize(width: number, height: number, scale: number): void;
  contentHeight(): number;
  setScroll(scroll: number): void;
  readonly scroll: number;
  nextRequest(): number;
  deliver(id: number, rgba: Uint8Array): boolean;
  fail(id: number): void;
  click(x: number, y: number): number;
  moveSelection(columns: number, rows: number): number;
  /** Pinch to zoom (#6876); points are in the canvas's CSS pixels, times in
   * seconds. The grid ignores `setScroll` between begin and end. */
  pinchBegin(x: number, y: number): boolean;
  pinchMove(x: number, y: number, scale: number, time: number): void;
  pinchEnd(time: number): void;
  zoomStep(by: number): void;
  advance(seconds: number): boolean;
  /** True once after the grid changed its own scroll or height. */
  takeMoved(): boolean;
  setCalm(isCalm: boolean): void;
  /** 0 for whole photos, negative for the grid's own columns, or else a
   * tile's side. */
  readonly zoom: number;
  setZoom(zoom: number): void;
  readonly columns: number;
  setAspect(id: number, aspect: number): void;
  readonly wholeSide: number;
  nextWholeRequest(): number;
  nextWholeDropped(): number;
  waitWhole(id: number): void;
  deliverWhole(
    id: number,
    width: number,
    height: number,
    rgba: Uint8Array,
    isSharp: boolean,
  ): boolean;
  failWhole(id: number): void;
  render(): boolean;
  free(): void;
}

interface RustGridGlue {
  default(init: { module_or_path: string }): Promise<unknown>;
  createGrid(
    canvas: HTMLCanvasElement,
    screenWidth: number,
    screenHeight: number,
  ): Promise<RustGrid>;
}

let pending: Promise<RustGridGlue> | null = null;

function loadGlue(): Promise<RustGridGlue> {
  pending ??= (async () => {
    const glue = (await import(/* @vite-ignore */ GRID_WASM_GLUE_URL)) as RustGridGlue;
    await glue.default({ module_or_path: GRID_WASM_URL });
    return glue;
  })().catch((error: unknown) => {
    pending = null;
    throw error;
  });
  return pending;
}

/** Opens a grid on `canvas`, with an atlas sized for this screen. */
export async function createRustGrid(canvas: HTMLCanvasElement): Promise<RustGrid> {
  const glue = await loadGlue();
  return glue.createGrid(canvas, screen.width, screen.height);
}
