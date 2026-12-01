// A zoomed photo must not move or resize when the geometry it was resolved
// against changes under it (#5736, #5740): the window moves to a display of
// another density, or the photo's real pixel size lands over the stored one.
// Runs the real `raw_wasm_canvas` module against a fake host.

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, it, expect, beforeAll, beforeEach } from 'vitest';

import * as rawWasm from '../../raw-pipeline/pkg/canvas/raw_wasm_canvas';
import { CanvasZoomGestures, type ZoomGestureHost } from './image-canvas.zoom-gestures';
import { installCanvasZoomWasm } from './image-canvas.zoom-wasm';

beforeAll(() => {
  const output = rawWasm.initSync({
    module: readFileSync(
      resolve(
        process.cwd(),
        'projects/maple-editor/src/lib/raw-pipeline/pkg/canvas/raw_wasm_canvas_bg.wasm',
      ),
    ),
  });
  installCanvasZoomWasm(rawWasm, output.memory);
});

describe('a zoomed photo across a change of geometry', () => {
  let pixelScale: number;
  let pan: { x: number; y: number };
  let wrap: { w: number; h: number };
  let native: { w: number; h: number };
  let dpr: number;
  let g: CanvasZoomGestures;

  beforeEach(() => {
    pixelScale = 0;
    pan = { x: 0, y: 0 };
    wrap = { w: 1000, h: 726 };
    native = { w: 4000, h: 2500 };
    dpr = 2;
    const host: ZoomGestureHost = {
      wrapSize: () => wrap,
      wrapRect: () =>
        ({
          left: 0,
          top: 0,
          width: wrap.w,
          height: wrap.h,
          right: wrap.w,
          bottom: wrap.h,
        }) as DOMRect,
      nativeSize: () => native,
      devicePixelRatio: () => dpr,
      pixelScale: () => pixelScale,
      pan: () => pan,
      commitView: (ps, p) => {
        pixelScale = ps;
        pan = p;
      },
      holdsAtFit: () => false,
      pointerOwnedByEdit: () => false,
      moveDivider: () => {},
    };
    g = new CanvasZoomGestures(host);
    g.reframe(false);
  });

  function zoomTo100WithPan(x: number): void {
    pixelScale = 1;
    pan = { x, y: 0 };
    g.reclamp();
  }

  it('keeps the image point at the centre when the window moves to a lower-density display', () => {
    zoomTo100WithPan(-100);
    expect(pan).toEqual({ x: -100, y: 0 });

    dpr = 1;
    g.reframe(false);

    expect(pixelScale).toBe(1);
    expect(pan.x).toBeCloseTo(-200, 9);
    expect(pan.y).toBeCloseTo(0, 9);
  });

  it('keeps a photo at fit at fit across a density change', () => {
    dpr = 1;
    g.reframe(false);

    expect(pixelScale).toBe(0);
    expect(pan).toEqual({ x: 0, y: 0 });
  });

  it('keeps the photo where it was on screen when its real size lands over the stored size', () => {
    native = { w: 3000, h: 2000 };
    g.reframe(false);
    zoomTo100WithPan(-100);
    expect(pixelScale).toBe(1);

    native = { w: 12000, h: 8000 };
    g.reframe(true);

    expect(pixelScale).toBeCloseTo(0.25, 9);
    expect(pan.x).toBeCloseTo(-100, 9);
  });

  it('opens at fit when the first extent lands after a zoom made against none', () => {
    native = { w: 0, h: 0 };
    g.reframe(false);
    pixelScale = 3;
    g.reclamp();

    native = { w: 4000, h: 2500 };
    g.reframe(true);

    expect(pixelScale).toBe(0);
    expect(pan).toEqual({ x: 0, y: 0 });
  });
});
