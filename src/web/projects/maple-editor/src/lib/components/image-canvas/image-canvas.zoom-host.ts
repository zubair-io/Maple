// ImageCanvasZoomHost — wires `CanvasZoomGestures` (gesture recognition over
// the shared Rust zoom model, `image-canvas.zoom-gestures.ts`) into the
// component: the CSS-scale zoom view, the zoom badge, and the divider/keyboard
// entry points the template and `@HostListener` call through. Kept apart from
// `ImageCanvasComponent` for its file-size budget (#2683, #2311).

import {
  DestroyRef,
  computed,
  effect,
  inject,
  signal,
  untracked,
  type ElementRef,
  type Signal,
} from '@angular/core';
import { readDevicePixelRatio, watchDevicePixelRatio } from './image-canvas.zoom-density';
import { CanvasZoomGestures } from './image-canvas.zoom-gestures';
import { canvasZoomModule, loadCanvasZoomWasm } from './image-canvas.zoom-wasm';
import type { LibraryStateService } from '../../state/library-state.service';
import type { ImageCanvasService } from './image-canvas.service';
import type { PhotoFrameView } from './photo-frame-handoff.service';
import { pixelScaleFor, type ImageCanvasFrameHandoff } from './image-canvas.frame-handoff';

/** The slice of `ImageCanvasComponent` the zoom host reaches back into. */
export interface ZoomHostHost {
  readonly canvasSvc: ImageCanvasService;
  readonly state: LibraryStateService;
  readonly wrapRef: ElementRef<HTMLElement>;
  readonly wrapW: Signal<number>;
  readonly wrapH: Signal<number>;
  /** The extent the draw sizes the photo by; the model must size by the same one. */
  readonly imageExtent: Signal<{ w: number; h: number } | null>;
  readonly frameHandoff: Pick<ImageCanvasFrameHandoff, 'openingView'>;
}

export class ImageCanvasZoomHost {
  private readonly density = signal(readDevicePixelRatio());

  // pixelScale = REAL px per image px (0 = fit, 1 = 100%, cap 8 or fit/fill if larger, docs/zoom.md);
  // the draw/refine geometry works in CSS scale.
  readonly dpr = (): number => this.density();

  /** CSS-scale view of the zoom for the draw/refine geometry ('fit' | cssScale). */
  readonly cssZoom = computed<'fit' | number>(() => {
    const ps = this.host.canvasSvc.pixelScale();
    return ps === 0 ? 'fit' : ps / this.dpr();
  });

  readonly gestures: CanvasZoomGestures;

  /** Zoom badge: percent of the EFFECTIVE real scale, always visible. */
  readonly zoomLabel: Signal<string>;

  /** The badge's accessible name: the stop a click moves to. */
  readonly zoomBadgeAction: Signal<string>;

  private readonly nativeSize = (): { w: number; h: number } | null => this.host.imageExtent();

  constructor(private readonly host: ZoomHostHost) {
    void loadCanvasZoomWasm();
    this.gestures = new CanvasZoomGestures({
      wrapSize: () => ({ w: this.host.wrapW(), h: this.host.wrapH() }),
      wrapRect: () => this.host.wrapRef?.nativeElement?.getBoundingClientRect() ?? null,
      nativeSize: () => this.nativeSize(),
      devicePixelRatio: () => this.dpr(),
      pixelScale: () => this.host.canvasSvc.pixelScale(),
      pan: () => this.host.canvasSvc.pan(),
      holdsAtFit: () => this.host.canvasSvc.holdsAtFit(),
      pointerOwnedByEdit: (pointerId) => this.host.canvasSvc.isEditOwnedPointer(pointerId),
      commitView: (pixelScale, pan) => {
        this.host.canvasSvc.pixelScale.set(pixelScale);
        this.host.canvasSvc.pan.set(pan);
      },
      moveDivider: (clientX) => {
        const rect = this.host.wrapRef.nativeElement.getBoundingClientRect();
        this.host.canvasSvc.setSplit((clientX - rect.left) / rect.width);
      },
    });
    this.zoomLabel = computed(() => this.gestures.zoomPercent());
    this.zoomBadgeAction = computed(() => {
      const next = this.gestures.nextBadgeStop();
      const stops = canvasZoomModule()?.glue.CanvasZoomStop;
      if (next === stops?.Fill) return 'Zoom to fill';
      if (next === stops?.ActualSize) return 'Zoom to 100%';
      return 'Zoom to fit';
    });
    inject(DestroyRef).onDestroy(watchDevicePixelRatio((ratio) => this.density.set(ratio)));
    // The zoom is carried across a resize, a change of display density, a
    // crop and the photo's real size landing, so the image point at the
    // centre stays there (the model's geometry rule, #5736, #5740). A newly
    // focused photo keeps the zoom as set and is only re-resolved: its stored
    // size can be a thumbnail's, which is no measure of the zoom to keep, and
    // its real size landing is carried only once the user has zoomed on it.
    let focusedId: string | null = null;
    let viewAtOpen: { pixelScale: number; x: number; y: number } | null = null;
    let hadNativeDimensions = false;
    let handed: { pixelScale: number; x: number; y: number } | null = null;
    effect(() => {
      const openingView = this.host.frameHandoff.openingView();
      const zoomModel = canvasZoomModule();
      this.host.wrapW();
      this.host.wrapH();
      this.nativeSize();
      this.dpr();
      const id = this.host.state.focusedAsset()?.id ?? null;
      const hasNativeDimensions = this.host.canvasSvc.nativeDimensions() !== null;
      const realSizeLanded = hasNativeDimensions && !hadNativeDimensions;
      hadNativeDimensions = hasNativeDimensions;
      if (openingView) {
        // The viewer's view, resolved afresh against each better size of the
        // photo until the real one is in, or the user zooms.
        focusedId = id;
        viewAtOpen = null;
        untracked(() => {
          handed = this.openAt(openingView, handed, hasNativeDimensions);
        });
        return;
      }
      handed = null;
      if (!zoomModel) return;
      untracked(() => {
        const { canvasSvc } = this.host;
        if (id !== focusedId) {
          focusedId = id;
          this.gestures.reclamp();
          const { x, y } = canvasSvc.pan();
          viewAtOpen = { pixelScale: canvasSvc.pixelScale(), x, y };
          return;
        }
        const { x, y } = canvasSvc.pan();
        const untouchedSinceOpen =
          viewAtOpen !== null &&
          viewAtOpen.pixelScale === canvasSvc.pixelScale() &&
          viewAtOpen.x === x &&
          viewAtOpen.y === y;
        if (hasNativeDimensions) viewAtOpen = null;
        if (untouchedSinceOpen) this.gestures.reclamp();
        else this.gestures.reframe(realSizeLanded);
      });
    });
    effect(() => {
      if (this.host.canvasSvc.holdsAtFit()) untracked(() => this.gestures.endLiveGestures());
    });
    effect(() => this.host.canvasSvc.pointerEditsAtZoom.set(this.gestures.pointerEditsAtZoom()));
    // Keyboard ⌘= / ⌘- (#2450): the shell's command router posts a bounded
    // step request; only this host has the geometry to answer it. `seq`
    // guards against re-running for a request already answered.
    let answered = 0;
    effect(() => {
      const request = this.host.canvasSvc.stepZoomRequest();
      if (request.seq === 0 || request.seq === answered) return;
      answered = request.seq;
      untracked(() => this.gestures.stepZoom(request.direction));
    });
  }

  private openAt(
    view: PhotoFrameView,
    last: { pixelScale: number; x: number; y: number } | null,
    sizeIsReal: boolean,
  ): { pixelScale: number; x: number; y: number } | null {
    const { canvasSvc, frameHandoff } = this.host;
    const now = { pixelScale: canvasSvc.pixelScale(), ...canvasSvc.pan() };
    if (last && (last.pixelScale !== now.pixelScale || last.x !== now.x || last.y !== now.y)) {
      frameHandoff.openingView.set(null);
      this.gestures.reframe(sizeIsReal);
      return null;
    }
    const extent = this.nativeSize();
    if (!extent) return last;
    canvasSvc.pixelScale.set(
      pixelScaleFor(view, extent, this.host.wrapW(), this.host.wrapH(), this.dpr()),
    );
    canvasSvc.pan.set({ x: view.x, y: view.y });
    this.gestures.reclamp();
    if (sizeIsReal && canvasZoomModule()) frameHandoff.openingView.set(null);
    return { pixelScale: canvasSvc.pixelScale(), ...canvasSvc.pan() };
  }

  /** Cmd/Ctrl+0 → fit, Cmd/Ctrl+1 → 100% (bare 0/1 stay S5 tool/rating keys). */
  onKeydown(e: KeyboardEvent): void {
    this.gestures.onKeydown(e, !!this.host.state.focusedAsset());
  }

  onDividerDrag(e: PointerEvent): void {
    this.gestures.onDividerDown(e, this.host.wrapRef.nativeElement);
  }
}
