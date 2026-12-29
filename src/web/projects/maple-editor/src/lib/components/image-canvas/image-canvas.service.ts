// ImageCanvasService — pan/zoom/before-after state signals + decoded pixel data for scopes.

import { Injectable, signal, computed } from '@angular/core';
import type { DecodedImage } from '../../raw-pipeline/raw-pipeline.types';
import type { EffectivePx } from './image-canvas.draw2d';

export type FitFootprintOverlay = 'crop' | 'mask' | 'heal' | 'guide';

@Injectable({ providedIn: 'root' })
export class ImageCanvasService {
  /**
   * Continuous zoom as REAL screen pixels per image pixel (#1100,
   * docs/zoom.md): `0` = fit (auto-computed from viewport/native),
   * `1.0` = true 100% (1 image px = 1 device px — dpr-aware, pixel-perfect
   * on retina), capped at 8.0 or the larger of fit and fill. Written by the shared Rust zoom model through
   * `image-canvas.zoom-gestures.ts`; `zoomToFit` / `zoomTo100` below set
   * exactly the model's fit and centred-100% states.
   */
  readonly pixelScale = signal<number>(0);
  readonly pan = signal<{ x: number; y: number }>({ x: 0, y: 0 });

  /**
   * True while nothing overflows the viewport (fit or below), so a plain
   * drag or wheel on the canvas is the editor's scrub / tool nudge rather
   * than a pan. Published by the canvas from the shared zoom model's input
   * routing; fit-only until a canvas mounts.
   */
  readonly pointerEditsAtZoom = signal(true);
  readonly beforeAfterSplitX = signal<number | null>(null);

  private readonly editOwnedPointers = new Set<number>();

  private readonly fitFootprintOverlays = signal<ReadonlySet<FitFootprintOverlay>>(new Set());

  /**
   * Overlays that draw at the fit footprint register here; their handles only
   * sit on the photo at fit + zero pan. Drop one from `FitFootprintOverlay`
   * once it follows the zoom transform.
   */
  readonly holdsAtFit = computed(() => this.fitFootprintOverlays().size > 0);

  /**
   * The editor's scrub took this pointer at pointer-down and keeps it until
   * release (#5816): the canvas wrap never pans from it, whatever the zoom
   * becomes in between.
   */
  claimPointerForEdit(pointerId: number): void {
    this.editOwnedPointers.add(pointerId);
  }

  releaseEditPointer(pointerId: number): void {
    this.editOwnedPointers.delete(pointerId);
  }

  isEditOwnedPointer(pointerId: number): boolean {
    return this.editOwnedPointers.has(pointerId);
  }

  setFitFootprintOverlay(overlay: FitFootprintOverlay, active: boolean): void {
    this.fitFootprintOverlays.update((current) => {
      if (current.has(overlay) === active) return current;
      const next = new Set(current);
      if (active) next.add(overlay);
      else next.delete(overlay);
      return next;
    });
  }

  /** Native, display-oriented image dimensions for geometry consumers such as
   * crop. Kept beside zoom/pan because the live renderer is the authoritative
   * producer; asset metadata may still be hydrating when its first frame lands. */
  readonly nativeDimensions = signal<{ w: number; h: number } | null>(null);

  /** Current decoded image pixels — set by ImageCanvasComponent on decode. */
  readonly currentPixels = signal<DecodedImage | null>(null);

  /**
   * Aspect of the bitmap currently painted, or `null` before the first paint.
   * A cropped render is a different aspect than the source, so this — not the
   * asset's stored full-frame dims — is what the draw transform is sized from
   * (#638). Held here rather than in the component so the white-balance pick
   * overlay (#2434) can invert the same transform the canvas painted with.
   */
  readonly paintedAspect = signal<{ w: number; h: number } | null>(null);

  /** Where the photo is drawn, for whatever lies over it. */
  readonly effectivePx = signal<EffectivePx | null>(null);

  readonly showBeforeAfter = computed(() => this.beforeAfterSplitX() !== null);

  // ── Momentary before/after (#2450) ─────────────────────────────────────
  // A press-and-hold peek: the whole frame shows "before" while held, then
  // the split returns to exactly what it was (latched or off). Zoom and pan
  // are separate signals, so both modes preserve them by construction.
  private readonly _peeking = signal<boolean>(false);
  private peekRestore: number | null = null;

  /** True while a momentary peek holds the whole frame at "before". */
  readonly peekingBefore = computed(() => this._peeking());

  /** The latched split toggle's own state — a peek does not count. */
  readonly latchedBeforeAfter = computed(
    () => !this._peeking() && this.beforeAfterSplitX() !== null,
  );

  beginPeekBefore(): void {
    if (this._peeking()) return;
    this.peekRestore = this.beforeAfterSplitX();
    this._peeking.set(true);
    this.beforeAfterSplitX.set(1);
  }

  endPeekBefore(): void {
    if (!this._peeking()) return;
    this._peeking.set(false);
    this.beforeAfterSplitX.set(this.peekRestore);
    this.peekRestore = null;
  }

  // ── Bounded step zoom by request (#2450) ───────────────────────────────
  // The step needs the viewport/native geometry only the zoom host holds, so keyboard ⌘= / ⌘- post a request here and the zoom host
  // answers it — the same bounded, centre-anchored step the toolbar and the
  // wheel use.
  readonly stepZoomRequest = signal<{ readonly seq: number; readonly direction: 1 | -1 }>({
    seq: 0,
    direction: 1,
  });

  requestStepZoom(direction: 1 | -1): void {
    this.stepZoomRequest.update((r) => ({ seq: r.seq + 1, direction }));
  }

  toggleBeforeAfter(): void {
    if (this._peeking()) return;
    if (this.beforeAfterSplitX() !== null) {
      this.beforeAfterSplitX.set(null);
    } else {
      this.beforeAfterSplitX.set(0.5);
    }
  }

  setSplit(x: number): void {
    this.beforeAfterSplitX.set(Math.max(0.02, Math.min(0.98, x)));
  }

  /** Fit: pixelScale 0 + recentered pan (docs/zoom.md Fit button). */
  zoomToFit(): void {
    this.pixelScale.set(0);
    this.pan.set({ x: 0, y: 0 });
  }

  /** True 100% (pixel-perfect) + recentered pan (docs/zoom.md 100% button). */
  zoomTo100(): void {
    if (this.holdsAtFit()) return;
    this.pixelScale.set(1);
    this.pan.set({ x: 0, y: 0 });
  }
}
