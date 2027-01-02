// The photo grid (maple-surfaces-web): loading, drawing and pinch to zoom from
// `maple-surfaces`, on WebGPU with a WebGL2 fallback. It is an unthreaded
// module like the canvas zoom model, loaded on the main thread.

import { GRID_WASM_GLUE_URL, GRID_WASM_URL } from '../../raw-pipeline/wasm-asset-url';

/** The grid as `maple-surfaces-web` exports it. Ids are photo indexes; `-1`
 * means none. */
export interface RustGrid {
  /** Four numbers a photo, and each photo's index before or -1; leave those
   * out when only the places changed. */
  arrange(rects: Float32Array, height: number, previous?: Int32Array): boolean;
  setHead(head: number): void;
  setBottomInset(inset: number): void;
  resize(width: number, height: number, scale: number): void;
  contentHeight(): number;
  setScroll(scroll: number): void;
  readonly scroll: number;
  readonly offset: number;
  readonly isPlaced: boolean;
  rect(id: number): Float32Array | undefined;
  /** The first photo on screen and the one after the last, apart so that a
   * frame allocates nothing to ask. */
  readonly shownFirst: number;
  readonly shownEnd: number;
  readonly missing: number;
  setLook(id: number, look: number): void;
  setFrameInset(inset: number): void;
  setColours(rgb: Float32Array): void;
  nextRequest(): number;
  nextDropped(): number;
  wait(id: number): void;
  deliver(id: number, width: number, height: number, rgba: Uint8Array): boolean;
  fail(id: number): void;
  reload(id: number): void;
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
  /** 0 for whole photos, negative for the page's own places, or else a
   * tile's side. */
  readonly zoom: number;
  setZoom(zoom: number): void;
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
