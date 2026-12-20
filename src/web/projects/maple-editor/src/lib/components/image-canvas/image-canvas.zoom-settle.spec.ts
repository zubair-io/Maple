// The eased settle after a pinch release (#6773), over the real
// `raw_wasm_canvas` module: the release lands at once in the model, and the
// view eases there from where the fingers left it along the core's spring.

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, it, expect, beforeAll, beforeEach, afterEach, vi } from 'vitest';

import * as rawWasm from '../../raw-pipeline/pkg/canvas/raw_wasm_canvas';
import { CanvasZoomGestures, type ZoomGestureHost } from './image-canvas.zoom-gestures';
import { installCanvasZoomWasm } from './image-canvas.zoom-wasm';
import { settleFrame } from './image-canvas.zoom-settle';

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

describe('the eased settle after a pinch release', () => {
  // 1000×726 CSS wrap, dpr 2, 4000×2500 native: fit 0.5, floor 0.25.
  const FIT = 0.5;
  const FLOOR = FIT * 0.5;
  const CENTRE = { x: 500, y: 363 };
  let pixelScale: number;
  let pan: { x: number; y: number };
  let shown: number[];
  let g: CanvasZoomGestures;

  beforeEach(() => {
    vi.useFakeTimers({ toFake: ['requestAnimationFrame', 'cancelAnimationFrame', 'performance'] });
    pixelScale = 0;
    pan = { x: 0, y: 0 };
    shown = [];
    const host: ZoomGestureHost = {
      wrapSize: () => ({ w: 1000, h: 726 }),
      wrapRect: () => ({ left: 0, top: 0, width: 1000, height: 726 }) as DOMRect,
      nativeSize: () => ({ w: 4000, h: 2500 }),
      devicePixelRatio: () => 2,
      pixelScale: () => pixelScale,
      pan: () => pan,
      commitView: (ps, p) => {
        pixelScale = ps;
        pan = p;
        shown.push(ps);
      },
      holdsAtFit: () => false,
      pointerOwnedByEdit: () => false,
      moveDivider: () => {},
    };
    g = new CanvasZoomGestures(host);
  });

  afterEach(() => vi.useRealTimers());

  function press(fromSpread: number, toSpread: number): void {
    g.onPointerDown({ pointerId: 1, clientX: CENTRE.x - fromSpread / 2, clientY: CENTRE.y });
    g.onPointerDown({ pointerId: 2, clientX: CENTRE.x + fromSpread / 2, clientY: CENTRE.y });
    g.onPointerMove({ pointerId: 1, clientX: CENTRE.x - toSpread / 2, clientY: CENTRE.y });
    g.onPointerMove({ pointerId: 2, clientX: CENTRE.x + toSpread / 2, clientY: CENTRE.y });
  }

  function lift(spread: number): void {
    g.onPointerUp({ pointerId: 1, clientX: CENTRE.x - spread / 2, clientY: CENTRE.y });
    g.onPointerUp({ pointerId: 2, clientX: CENTRE.x + spread / 2, clientY: CENTRE.y });
  }

  it('a release past the floor eases back to it, slow at both ends', () => {
    press(200, 20);
    const stretched = pixelScale;
    expect(stretched).toBeLessThan(FLOOR);
    lift(20);
    expect(pixelScale).toBe(stretched);
    shown = [];
    vi.advanceTimersByTime(400);
    expect(pixelScale).toBeCloseTo(FLOOR, 12);
    expect(pan).toEqual({ x: 0, y: 0 });
    const steps = shown.slice(1).map((scale, i) => scale - shown[i]);
    expect(steps.every((step) => step >= 0)).toBe(true);
    const fastest = Math.max(...steps);
    expect(steps[0]).toBeLessThan(fastest);
    expect(steps[steps.length - 2]).toBeLessThan(fastest);
  });

  it('a pinch that grabs the spring-back starts from the frame on screen and springs back again', () => {
    press(200, 20);
    lift(20);
    vi.advanceTimersByTime(48);
    const grabbed = pixelScale;
    expect(grabbed).toBeLessThan(FLOOR);
    press(200, 200);
    expect(pixelScale).toBeCloseTo(grabbed, 12);
    lift(200);
    vi.advanceTimersByTime(400);
    expect(pixelScale).toBeCloseTo(FLOOR, 12);
  });

  it('a command mid-settle wins over the settle', () => {
    press(200, 197);
    lift(197);
    vi.advanceTimersByTime(48);
    g.stepZoom(1);
    const stepped = pixelScale;
    vi.advanceTimersByTime(400);
    expect(pixelScale).toBe(stepped);
  });

  it('a zoom written to the view mid-settle is adopted, not overwritten by the landing', () => {
    press(200, 20);
    lift(20);
    vi.advanceTimersByTime(48);
    pixelScale = 1;
    pan = { x: 0, y: 0 };
    g.reclamp();
    vi.advanceTimersByTime(400);
    expect(pixelScale).toBe(1);
  });

  it('a settle frame is the core settle, and nothing moves between equal frames', () => {
    const from = { scale: 0.2, x: 30, y: -10 };
    const to = { scale: 0.25, x: 0, y: 0 };
    expect(settleFrame(from, to, 0)).toEqual(from);
    expect(settleFrame(from, to, 1)).toBeNull();
    expect(settleFrame(to, to, 0.1)).toBeNull();
  });
});
