// image-canvas.zoom-settle.ts — the eased settle after a pinch release
// (#6773; docs/zoom.md § Continuity). The release commits where the zoom
// lands at once; the picture then moves there from the frame the fingers
// left, along the shared core's spring (`canvas_settle_frame`), one frame
// per animation frame. Only the clock and the painting live here.
//
// A write to the view by anyone else (a command, a drag, a resize) ends the
// settle where it is: that write already moved on from the landing. A pinch
// that lands mid-settle interrupts it and takes over from the frame shown.

import { canvasZoomModule, type CanvasZoomEngine } from './image-canvas.zoom-wasm';

/** A zoom as drawn: real pixels per image pixel (never 0 for fit), pan in CSS px. */
export interface ShownFrame {
  readonly scale: number;
  readonly x: number;
  readonly y: number;
}

/** The view a settle paints: the gesture host's committed zoom. */
export interface SettleView {
  pixelScale(): number;
  pan(): { x: number; y: number };
  commitView(pixelScale: number, pan: { x: number; y: number }): void;
}

export interface SettleClock {
  /** Milliseconds. */
  now(): number;
  frame(callback: () => void): number;
  cancel(handle: number): void;
}

const BROWSER_CLOCK: SettleClock = {
  now: () => performance.now(),
  frame: (callback) => requestAnimationFrame(callback),
  cancel: (handle) => cancelAnimationFrame(handle),
};

interface Run {
  readonly view: SettleView;
  readonly from: ShownFrame;
  readonly to: ShownFrame;
  /** The committed landing, `pixelScale` 0 for fit. */
  readonly landing: { readonly pixelScale: number; readonly pan: { x: number; y: number } };
  readonly start: number;
  shown: ShownFrame;
  handle: number;
}

/** The frame the engine's state draws. */
export function shownFrame(engine: CanvasZoomEngine): ShownFrame {
  return { scale: engine.effectiveScale(), x: engine.panX, y: engine.panY };
}

/** The core's settle frame `seconds` in, or null once it has arrived or nothing moves. */
export function settleFrame(from: ShownFrame, to: ShownFrame, seconds: number): ShownFrame | null {
  const module = canvasZoomModule();
  if (!module) return null;
  const { glue } = module;
  if (!glue.canvas_settle_frame(from.scale, from.x, from.y, to.scale, to.x, to.y, seconds)) {
    return null;
  }
  const slot = glue.CanvasSlot;
  const scratch = new Float64Array(module.memory.buffer, glue.canvas_scratch_ptr(), slot.Count);
  return {
    scale: scratch[slot.SettleScale],
    x: scratch[slot.SettlePanX],
    y: scratch[slot.SettlePanY],
  };
}

export class ZoomSettle {
  private run: Run | null = null;
  private held: ShownFrame | null = null;

  constructor(private readonly clock: SettleClock = BROWSER_CLOCK) {}

  /**
   * True while the view shows a frame this settle painted, which the model
   * does not hold. A view someone else has written since ends the settle.
   */
  painting(): boolean {
    const run = this.run;
    if (run && !this.showing(run)) this.stop();
    return this.run !== null;
  }

  /**
   * The view has just been committed at `to`; animate it there from `from`,
   * the frame on screen before the commit.
   */
  start(view: SettleView, from: ShownFrame, to: ShownFrame): void {
    this.stop();
    const first = settleFrame(from, to, 0);
    if (!first) return;
    const run: Run = {
      view,
      from,
      to,
      landing: { pixelScale: view.pixelScale(), pan: view.pan() },
      start: this.clock.now(),
      shown: first,
      handle: 0,
    };
    this.run = run;
    this.paint(run, first);
  }

  /**
   * A pinch takes over: stop on the frame shown, kept for `takeHeld`, so the
   * pinch starts from what is on screen.
   */
  interrupt(): void {
    const run = this.run;
    if (!run) return;
    this.stop();
    if (this.showing(run)) this.held = run.shown;
  }

  /** The frame an interrupt stopped on, once. */
  takeHeld(): ShownFrame | null {
    const held = this.held;
    this.held = null;
    return held;
  }

  private stop(): void {
    if (this.run) this.clock.cancel(this.run.handle);
    this.run = null;
    this.held = null;
  }

  private paint(run: Run, frame: ShownFrame): void {
    run.shown = frame;
    run.view.commitView(frame.scale, { x: frame.x, y: frame.y });
    run.handle = this.clock.frame(() => this.tick(run));
  }

  private tick(run: Run): void {
    if (this.run !== run) return;
    if (!this.showing(run)) {
      this.run = null;
      return;
    }
    const next = settleFrame(run.from, run.to, (this.clock.now() - run.start) / 1000);
    if (next) {
      this.paint(run, next);
      return;
    }
    this.run = null;
    run.view.commitView(run.landing.pixelScale, run.landing.pan);
  }

  private showing(run: Run): boolean {
    const pan = run.view.pan();
    return (
      run.view.pixelScale() === run.shown.scale && pan.x === run.shown.x && pan.y === run.shown.y
    );
  }
}
