// The editor canvas's side of `PhotoFrameHandoffService`: it opens on the
// picture and view the viewer was showing, and leaves its own behind on close.

import {
  computed,
  effect,
  signal,
  untracked,
  type EffectRef,
  type Injector,
  type Signal,
} from '@angular/core';
import type { AssetId } from '../../models/asset';
import type { Crop } from '../../models/adjustment-model';
import { cropCut } from './image-canvas.crop-cut';
import type { ImageCanvasComponent } from './image-canvas.component';
import type { EffectivePx } from './image-canvas.draw2d';
import type { PhotoSize } from './photo-rect';
import type { DetailOverlay } from './image-canvas.native-detail';
import type { ImageCanvasService } from './image-canvas.service';
import type {
  PhotoFrame,
  PhotoFrameHandoffService,
  PhotoFrameView,
} from './photo-frame-handoff.service';

/** The longest edge a frame is kept at: every browser can hold a canvas this size. */
export const MAX_FRAME_LONG_EDGE = 4096;
/** A photo zoomed in so far that it shows more pixels than that is kept at the size it
 * shows, up to this many pixels: the sharp patch goes soft at any other size. */
export const MAX_ZOOMED_FRAME_PIXELS = 8192 * 8192;
/** No browser draws a canvas longer than this. */
const MAX_CANVAS_EDGE = 16384;

export interface FramePixels {
  readonly pixels: ImageBitmap | HTMLCanvasElement;
  /** A canvas a worker draws into doesn't tell its own size reliably. */
  readonly width: number;
  readonly height: number;
  /** The sharp patch drawn over `pixels` when zoomed to 100% or more. */
  readonly detail?: DetailOverlay | null;
}

/** What the canvas is showing at the moment it closes. */
export interface ShownFrame {
  readonly assetId: AssetId;
  readonly source: FramePixels | null;
  /** The crop to apply when `source` is the whole photo (the Crop tool is up). */
  readonly pendingCrop: Crop | null;
  /** The photo's edits, if `source` shows them all: a render may still be on
   * its way, or have failed. */
  readonly edits: string | null;
  /** The size the photo is shown by; null where the picture's own shape is the better one. */
  readonly extent: PhotoSize | null;
}

export interface FrameHandoffHost {
  readonly canvasSvc: ImageCanvasService;
  /** What the 2D canvas shows: the last photo's picture until the next one has its own. */
  readonly imageBitmap: Signal<ImageBitmap | null>;
  /** A live GPU session, always of the photo that is open, is presenting. */
  readonly gpuShown: Signal<boolean>;
}

/** The editor's zoom and pan, freed of the photo's pixel size. */
export function viewOf(
  shown: Pick<EffectivePx, 'scale' | 'fitScale'> | null,
  pan: { x: number; y: number },
): PhotoFrameView {
  if (!shown?.scale || !shown.fitScale) return { zoom: 1, x: 0, y: 0 };
  const zoom = shown.scale / shown.fitScale;
  return Math.abs(zoom - 1) < 0.005 ? { zoom: 1, x: 0, y: 0 } : { zoom, x: pan.x, y: pan.y };
}

/** `pixelScale` (0 = fit) that shows a photo of `extent` at `view`. */
export function pixelScaleFor(
  view: PhotoFrameView,
  extent: { w: number; h: number },
  wrapW: number,
  wrapH: number,
  dpr: number,
): number {
  if (view.zoom === 1) return 0;
  return view.zoom * Math.min(wrapW / extent.w, wrapH / extent.h) * dpr;
}

/** Some browsers read a canvas a worker draws into as empty instead of failing. */
function isBlank(canvas: HTMLCanvasElement): boolean {
  const probe = document.createElement('canvas');
  probe.width = probe.height = 8;
  const ctx = probe.getContext('2d');
  if (!ctx) return true;
  ctx.drawImage(canvas, 0, 0, 8, 8);
  return !ctx.getImageData(0, 0, 8, 8).data.some((value, i) => i % 4 === 3 && value > 0);
}

/** Copies the picture, since the canvas and its GPU session go with the editor.
 * `shownLongEdge`: how many screen pixels the whole photo is long at its zoom. */
export function snapshotFrame(
  source: FramePixels,
  crop: Crop | null,
  shownLongEdge = 0,
): HTMLCanvasElement | null {
  const { width, height } = cropCut(crop, frameSize(source).width, frameSize(source).height);
  const longest = Math.sqrt(
    (MAX_ZOOMED_FRAME_PIXELS * Math.max(width, height)) / Math.min(width, height),
  );
  const zoomed = Math.floor(Math.min(Math.ceil(shownLongEdge), longest, MAX_CANVAS_EDGE));
  // A browser that can't hold the larger canvas gives a blank one.
  return (
    (zoomed > MAX_FRAME_LONG_EDGE ? copyFrame(source, crop, zoomed) : null) ??
    copyFrame(source, crop, MAX_FRAME_LONG_EDGE)
  );
}

/** The patch has the photo's own pixels: at the size of the smaller picture
 * beneath it, it would go soft. */
function frameSize({ width, height, detail }: FramePixels): { width: number; height: number } {
  return detail ? { width: detail.nativeW, height: detail.nativeH } : { width, height };
}

/** Draws the picture, then the sharp patch over it, into a `width` by `height` space. */
function drawFrame(
  ctx: CanvasRenderingContext2D,
  { pixels, detail }: FramePixels,
  width: number,
  height: number,
): void {
  ctx.drawImage(pixels, 0, 0, width, height);
  if (!detail) return;
  const { rect } = detail;
  ctx.drawImage(detail.bitmap, rect.x, rect.y, rect.width, rect.height);
}

function copyFrame(
  source: FramePixels,
  crop: Crop | null,
  maxLongEdge: number,
): HTMLCanvasElement | null {
  const { width, height } = frameSize(source);
  if (!width || !height) return null;
  const cut = cropCut(crop, width, height);
  const scale = Math.min(1, maxLongEdge / Math.max(cut.width, cut.height));
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(cut.width * scale));
  canvas.height = Math.max(1, Math.round(cut.height * scale));
  const ctx = canvas.getContext('2d', { colorSpace: 'display-p3' });
  if (!ctx) return null;
  try {
    ctx.imageSmoothingQuality = 'high';
    ctx.scale(canvas.width / cut.width, canvas.height / cut.height);
    ctx.translate(cut.lands.x, cut.lands.y);
    ctx.rotate((cut.angle * Math.PI) / 180);
    ctx.translate(-cut.pivot.x, -cut.pivot.y);
    drawFrame(ctx, source, width, height);
    return isBlank(canvas) ? null : canvas;
  } catch {
    // A surface that can't be read back: the viewer loads its own preview.
    return null;
  }
}

/** Reads what the canvas shows, before its session and bitmap are let go. */
export function shownFrameOf(canvas: ImageCanvasComponent): ShownFrame | null {
  const assetId = canvas.currentAssetId;
  if (!assetId) return null;
  const model = canvas.state.adjustmentFor(assetId)();
  const showsEdits = canvas.lastRenderedXmp === canvas.serializeForRender(model);
  return {
    assetId,
    source: framePixels(canvas, assetId),
    pendingCrop: canvas.cropSession.active() ? model.crop : null,
    edits: showsEdits ? canvas.xmpSerializer.serialize(model) : null,
    extent: canvas.shownExtent(),
  };
}

function framePixels(canvas: ImageCanvasComponent, assetId: AssetId): FramePixels | null {
  const surface = canvas.gpuPresent.surface;
  const painted = canvas.canvasSvc.paintedAspect();
  if (surface) return painted && { pixels: surface, width: painted.w, height: painted.h };
  const bitmap = canvas.frameHandoff.ownBitmap();
  // The camera's own preview has none of the photo's edits.
  if (!bitmap || canvas.hasProvisionalPreview(assetId)) return null;
  return {
    pixels: bitmap,
    width: bitmap.width,
    height: bitmap.height,
    detail: canvas.nativeDetail.visibleOverlay(),
  };
}

/** A picture's own pixels; null while it has none. */
function pictureSize(image: HTMLImageElement | HTMLCanvasElement): PhotoSize | null {
  const [w, h] =
    image instanceof HTMLImageElement
      ? [image.naturalWidth, image.naturalHeight]
      : [image.width, image.height];
  return w && h ? { w, h } : null;
}

export class ImageCanvasFrameHandoff {
  private readonly held = signal<PhotoFrame | null>(null);
  /** The view to open at, until the photo's real size is known. */
  readonly openingView = signal<PhotoFrameView | null>(null);
  /** The size the viewer fitted the photo by, for as long as the photo is open. */
  readonly viewerExtent = signal<PhotoSize | null>(null);
  /** The viewer's picture, shown until the photo's own pixels are up. */
  readonly picture = computed(() => this.held()?.image ?? null);
  /** The last photo's bitmap, still up when this one opened. */
  private readonly inherited = signal<ImageBitmap | null>(null);
  /** The bitmap, if it shows the photo that is open. */
  readonly ownBitmap = computed(() => {
    const bitmap = this.host.imageBitmap();
    return bitmap === this.inherited() ? null : bitmap;
  });
  private frames: number[] = [];
  private release?: EffectRef;

  constructor(
    private readonly host: FrameHandoffHost,
    private readonly service: PhotoFrameHandoffService,
  ) {}

  wire(injector: Injector): void {
    this.release = effect(
      () => {
        if (this.held() && (this.host.gpuShown() || this.ownBitmap())) this.releaseAfterPaint();
      },
      { injector },
    );
  }

  /** Hands the viewer what was shown, and lets go of the picture. */
  leave(shown: ShownFrame | null): void {
    if (shown) this.close(shown);
    this.release?.destroy();
    this.drop();
  }

  open(assetId: AssetId): void {
    this.drop();
    this.inherited.set(untracked(this.host.imageBitmap));
    const frame = this.service.claim(assetId, 'viewer');
    this.held.set(frame);
    this.openingView.set(frame?.view ?? null);
    this.viewerExtent.set(frame?.extent ?? null);
    const size = frame?.image && pictureSize(frame.image);
    if (size) this.host.canvasSvc.paintedAspect.set(size);
  }

  private close(shown: ShownFrame): void {
    const { canvasSvc } = this.host;
    const px = canvasSvc.effectivePx();
    const shownLongEdge = px ? Math.max(px.canvasW, px.canvasH) * window.devicePixelRatio : 0;
    this.service.hand({
      assetId: shown.assetId,
      from: 'editor',
      image: shown.source
        ? snapshotFrame(shown.source, shown.pendingCrop, shownLongEdge)
        : // Closed before its own pixels came up: the viewer gets its picture back.
          this.picture(),
      edits: shown.source ? shown.edits : this.held()?.edits,
      extent: shown.pendingCrop ? null : shown.extent,
      view: shown.pendingCrop ? { zoom: 1, x: 0, y: 0 } : viewOf(px, canvasSvc.pan()),
    });
  }

  /** The GPU frame reaches the screen up to a frame after its session reports it. */
  private releaseAfterPaint(): void {
    if (this.frames.length) return;
    this.frames.push(
      requestAnimationFrame(() => {
        this.frames.push(requestAnimationFrame(() => this.drop(false)));
      }),
    );
  }

  private drop(withView = true): void {
    for (const id of this.frames) cancelAnimationFrame(id);
    this.frames = [];
    this.held.set(null);
    if (withView) this.openingView.set(null);
  }
}
