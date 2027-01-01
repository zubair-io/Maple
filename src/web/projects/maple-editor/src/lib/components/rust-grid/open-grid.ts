import { InjectionToken } from '@angular/core';
import { RustGrid, createRustGrid } from './rust-grid-wasm';
import type { GridBox } from './grid-box';

export interface OpenGrid {
  readonly grid: RustGrid;
  readonly canvas: HTMLCanvasElement;
}

/** The page behind the photos, a photo still to come, one that failed and a
 * checked photo's outline, as Rust's `setColours` takes them. */
const COLOURS = ['--transit-base', '--transit-raised', '--transit-selected', '--transit-marker'];

/** How far a checked photo draws back from its outline. */
const FRAME_INSET = 5;

/** Opens a grid on a canvas of its own, first in `pin`. */
export async function openGrid(pin: HTMLElement, box: GridBox): Promise<OpenGrid> {
  const canvas = document.createElement('canvas');
  canvas.setAttribute('aria-hidden', 'true');
  sizeCanvas(canvas, box);
  const grid = await createRustGrid(canvas);
  pin.prepend(canvas);
  grid.setColours(readColours(pin));
  grid.setFrameInset(FRAME_INSET);
  return { grid, canvas };
}

/** How the grid is opened, which a test without a GPU replaces. */
export const GRID_OPENER = new InjectionToken<typeof openGrid>('GRID_OPENER', {
  providedIn: 'root',
  factory: () => openGrid,
});

/** Calls back when the GPU behind `canvas` goes away. */
export function watchLoss(canvas: HTMLCanvasElement, onLost: () => void): void {
  canvas.addEventListener('webglcontextlost', onLost, { once: true });
  // wgpu's own callback for this is dropped before it can run (wgpu 23).
  const context = canvas.getContext('webgpu') as WebGpuContext | null;
  void context?.getConfiguration?.()?.device.lost.then(onLost);
}

/** What is used of a `GPUCanvasContext`. */
interface WebGpuContext {
  getConfiguration?(): { device: { lost: Promise<unknown> } } | null;
}

/** Lets go of the canvas's GPU memory now, as browsers allow few at once. */
export function closeCanvas(canvas: HTMLCanvasElement): void {
  canvas.remove();
  canvas.getContext('webgl2')?.getExtension('WEBGL_lose_context')?.loseContext();
}

export function sizeCanvas(canvas: HTMLCanvasElement, { width, height }: GridBox): void {
  const scale = pixelRatio();
  canvas.style.width = `${width}px`;
  canvas.style.height = `${height}px`;
  canvas.width = Math.max(1, Math.round(width * scale));
  canvas.height = Math.max(1, Math.round(height * scale));
}

export function pixelRatio(): number {
  return window.devicePixelRatio || 1;
}

function readColours(element: HTMLElement): Float32Array {
  const context = new OffscreenCanvas(1, 1).getContext('2d', { willReadFrequently: true });
  const style = getComputedStyle(element);
  return Float32Array.from(
    COLOURS.flatMap((name) => {
      if (!context) return [0, 0, 0];
      context.fillStyle = style.getPropertyValue(name).trim();
      context.fillRect(0, 0, 1, 1);
      return [...context.getImageData(0, 0, 1, 1).data.slice(0, 3)].map((part) => part / 255);
    }),
  );
}
