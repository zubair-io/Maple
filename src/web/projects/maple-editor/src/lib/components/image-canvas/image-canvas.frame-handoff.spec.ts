import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { AssetId } from '../../models/asset';
import type { ImageCanvasComponent } from './image-canvas.component';
import { computeEffectivePx } from './image-canvas.draw2d';
import {
  ImageCanvasFrameHandoff,
  MAX_FRAME_LONG_EDGE,
  MAX_ZOOMED_FRAME_PIXELS,
  pixelScaleFor,
  shownFrameOf,
  snapshotFrame,
  viewOf,
} from './image-canvas.frame-handoff';
import type { DetailOverlay } from './image-canvas.native-detail';
import { ImageCanvasService } from './image-canvas.service';
import {
  PhotoFrameHandoffService,
  UNCLAIMED_FRAME_MS,
  type PhotoFrame,
} from './photo-frame-handoff.service';

const A = 'lib:a.dng' as AssetId;
const B = 'lib:b.dng' as AssetId;
const FIT = { zoom: 1, x: 0, y: 0 };

function frame(over: Partial<PhotoFrame> = {}): PhotoFrame {
  return { assetId: A, from: 'viewer', image: null, view: FIT, ...over };
}

function picture(width: number, height: number): HTMLCanvasElement {
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  return canvas;
}

describe('PhotoFrameHandoffService', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('gives a photo its frame once', () => {
    const service = TestBed.inject(PhotoFrameHandoffService);
    const handed = frame();
    service.hand(handed);
    expect(service.claim(A, 'viewer')).toBe(handed);
    expect(service.claim(A, 'viewer')).toBeNull();
  });

  it('never gives one photo the frame of another, and lets that frame go', () => {
    const service = TestBed.inject(PhotoFrameHandoffService);
    service.hand(frame());
    expect(service.claim(B, 'viewer')).toBeNull();
    expect(service.claim(A, 'viewer')).toBeNull();
  });

  it('does not give a screen the frame its own kind left', () => {
    const service = TestBed.inject(PhotoFrameHandoffService);
    service.hand(frame({ from: 'editor' }));
    expect(service.claim(A, 'viewer')).toBeNull();
    expect(service.claim(A, 'editor')).not.toBeNull();
  });

  it('lets go of a frame nobody claims', () => {
    const service = TestBed.inject(PhotoFrameHandoffService);
    service.hand(frame());
    vi.advanceTimersByTime(UNCLAIMED_FRAME_MS);
    expect(service.claim(A, 'viewer')).toBeNull();
  });
});

describe('the view handed between screens', () => {
  const wrap = { w: 393, h: 852 };

  it.each([
    ['landscape', { w: 6000, h: 4000 }],
    ['portrait', { w: 4000, h: 6000 }],
    ['panorama', { w: 12000, h: 2000 }],
  ])('puts a zoomed %s photo back in the same rectangle', (_name, extent) => {
    const view = { zoom: 2.5, x: -40, y: 12 };
    const dpr = 3;
    const pixelScale = pixelScaleFor(view, extent, wrap.w, wrap.h, dpr);
    const shown = computeEffectivePx(pixelScale / dpr, extent.w, extent.h, wrap.w, wrap.h);
    const back = viewOf(shown, { x: view.x, y: view.y });
    expect(back.zoom).toBeCloseTo(view.zoom, 9);
    expect(back).toMatchObject({ x: view.x, y: view.y });
  });

  it('keeps fit as fit', () => {
    const shown = computeEffectivePx('fit', 6000, 4000, wrap.w, wrap.h);
    expect(viewOf(shown, { x: 0, y: 0 })).toEqual(FIT);
    expect(pixelScaleFor(FIT, { w: 6000, h: 4000 }, wrap.w, wrap.h, 3)).toBe(0);
  });
});

describe('snapshotFrame', () => {
  const calls: unknown[][] = [];
  let alpha = 255;
  beforeEach(() => {
    calls.length = 0;
    alpha = 255;
    const record =
      (name: string) =>
      (...args: unknown[]) =>
        calls.push([name, ...args]);
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({
      scale: record('scale'),
      translate: record('translate'),
      rotate: record('rotate'),
      drawImage: record('drawImage'),
      getImageData: () => ({ data: [0, 0, 0, alpha] }),
    } as unknown as RenderingContext);
  });
  afterEach(() => vi.restoreAllMocks());

  it('keeps the picture at its own size', () => {
    const copy = snapshotFrame({ pixels: picture(1, 1), width: 2556, height: 1704 }, null);
    expect([copy?.width, copy?.height]).toEqual([2556, 1704]);
  });

  it('bounds what it keeps in memory', () => {
    const copy = snapshotFrame({ pixels: picture(1, 1), width: 12000, height: 8000 }, null);
    expect(copy?.width).toBe(MAX_FRAME_LONG_EDGE);
    expect(copy?.height).toBe(Math.round((MAX_FRAME_LONG_EDGE * 2) / 3));
  });

  it('keeps every pixel a zoomed photo shows, up to a larger limit', () => {
    const source = { pixels: picture(1, 1), width: 12000, height: 8000 };
    expect(snapshotFrame(source, null, 6000)?.width).toBe(6000);
    expect(snapshotFrame(source, null, 2560)?.width).toBe(MAX_FRAME_LONG_EDGE);
    const largest = snapshotFrame(source, null, 48000)!;
    expect((largest.width * largest.height) / MAX_ZOOMED_FRAME_PIXELS).toBeCloseTo(1, 3);
    // At 100% a 51 megapixel photo keeps its own size: any other would soften it.
    const camera = { ...source, width: 8256, height: 6192 };
    expect(snapshotFrame(camera, null, 8256)?.width).toBe(8256);
    expect(snapshotFrame({ ...source, width: 5000, height: 4000 }, null, 6000)?.width).toBe(5000);
  });

  it('keeps the sharp patch of a zoomed photo, in its place and at its own pixels', () => {
    const base = picture(1, 1);
    const detail = {
      bitmap: { width: 1600, height: 1200 } as ImageBitmap,
      rect: { x: 2000, y: 1000, width: 1600, height: 1200 },
      nativeW: 6000,
      nativeH: 4000,
    };
    const copy = snapshotFrame({ pixels: base, width: 2560, height: 1707, detail }, null, 6000);
    expect([copy?.width, copy?.height]).toEqual([6000, 4000]);
    expect(calls.filter(([name]) => name === 'drawImage').slice(0, 2)).toEqual([
      ['drawImage', base, 0, 0, 6000, 4000],
      ['drawImage', detail.bitmap, 2000, 1000, 1600, 1200],
    ]);
  });

  it('applies the crop when the Crop tool was showing the whole photo', () => {
    const crop = { top: 0.1, left: 0.25, bottom: 0.6, right: 0.75, angle: 10 };
    const copy = snapshotFrame({ pixels: picture(1, 1), width: 1000, height: 800 }, crop);
    expect([copy?.width, copy?.height]).toEqual([500, 400]);
    expect(calls).toContainEqual(['translate', 250, 320]);
    expect(calls).toContainEqual(['rotate', (10 * Math.PI) / 180]);
  });

  it('turns the shape with a crop turned a quarter', () => {
    const crop = { top: 0.1, left: 0.25, bottom: 0.6, right: 0.75, angle: 90 };
    const copy = snapshotFrame({ pixels: picture(1, 1), width: 1000, height: 800 }, crop);
    expect([copy?.width, copy?.height]).toEqual([400, 500]);
  });

  it('hands nothing when the surface reads back empty', () => {
    alpha = 0;
    expect(snapshotFrame({ pixels: picture(1, 1), width: 10, height: 10 }, null)).toBeNull();
  });

  it('leaves the viewer to its own preview when the surface cannot be read', () => {
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({
      scale: vi.fn(),
      translate: vi.fn(),
      rotate: vi.fn(),
      drawImage: () => {
        throw new DOMException('no', 'InvalidStateError');
      },
    } as unknown as RenderingContext);
    expect(snapshotFrame({ pixels: picture(1, 1), width: 10, height: 10 }, null)).toBeNull();
  });
});

describe('ImageCanvasFrameHandoff', () => {
  function harness() {
    const service = TestBed.inject(PhotoFrameHandoffService);
    const canvasSvc = TestBed.inject(ImageCanvasService);
    const imageBitmap = signal<ImageBitmap | null>(null);
    return {
      service,
      canvasSvc,
      imageBitmap,
      handoff: new ImageCanvasFrameHandoff(
        { canvasSvc, imageBitmap, gpuShown: signal(false) },
        service,
      ),
    };
  }
  const shown = { assetId: A, pendingCrop: null, edits: null, extent: { w: 40, h: 30 } };

  it("opens on the viewer's picture, at its shape and view", () => {
    const { service, canvasSvc, handoff } = harness();
    const image = picture(1280, 853);
    const view = { zoom: 2, x: 5, y: 0 };
    service.hand(frame({ image, view }));
    handoff.open(A);
    expect(handoff.picture()).toBe(image);
    expect(handoff.openingView()).toEqual(view);
    expect(canvasSvc.paintedAspect()).toEqual({ w: 1280, h: 853 });
  });

  it('shows nothing of the last photo when another opens', () => {
    const { service, handoff } = harness();
    service.hand(frame({ image: picture(10, 10) }));
    handoff.open(A);
    handoff.open(B);
    expect(handoff.picture()).toBeNull();
    expect(handoff.openingView()).toBeNull();
  });

  it('hands the viewer its own picture back when closed before the photo opened', () => {
    const { service, handoff } = harness();
    const image = picture(10, 10);
    service.hand(frame({ image }));
    handoff.open(A);
    handoff.leave({ ...shown, source: null });
    expect(service.claim(A, 'editor')?.image).toBe(image);
  });

  it('carries the size the photo is fitted by both ways', () => {
    const { service, handoff } = harness();
    service.hand(frame({ image: picture(10, 10), extent: { w: 1280, h: 853 } }));
    handoff.open(A);
    expect(handoff.viewerExtent()).toEqual({ w: 1280, h: 853 });
    handoff.leave({ ...shown, source: null });
    expect(service.claim(A, 'editor')?.extent).toEqual({ w: 40, h: 30 });
    // Another photo brings its own size, or none.
    handoff.open(B);
    expect(handoff.viewerExtent()).toBeNull();
  });

  it("never takes the last photo's bitmap for the one that is still loading", () => {
    const { service, handoff, imageBitmap } = harness();
    const bitmapOf = (width: number) => ({ width, height: 10 }) as ImageBitmap;
    const detail = { nativeW: 60 } as DetailOverlay;
    const shownFor = (assetId: AssetId) =>
      shownFrameOf({
        currentAssetId: assetId,
        lastRenderedXmp: 'exposure 2',
        state: { adjustmentFor: () => () => ({ crop: null }) },
        serializeForRender: () => 'exposure 2',
        xmpSerializer: { serialize: () => 'exposure 2' },
        frameHandoff: handoff,
        imageBitmap,
        gpuPresent: { surface: null },
        nativeDetail: { visibleOverlay: () => detail },
        canvasSvc: { paintedAspect: () => null },
        cropSession: { active: () => false },
        hasProvisionalPreview: () => false,
        shownExtent: () => ({ w: 40, h: 30 }),
      } as unknown as ImageCanvasComponent);

    handoff.open(A);
    imageBitmap.set(bitmapOf(20));
    expect(shownFor(A)?.source?.width).toBe(20);
    expect(shownFor(A)?.edits).toBe('exposure 2');
    expect(shownFor(A)?.source?.detail).toBe(detail);

    // B is open but not decoded: A's bitmap is still the one on the canvas.
    handoff.open(B);
    const loading = shownFor(B);
    expect(loading?.source).toBeNull();

    imageBitmap.set(bitmapOf(30));
    expect(shownFor(B)?.source?.width).toBe(30);

    handoff.leave(loading);
    expect(service.claim(B, 'editor')?.image).toBeNull();
  });

  it('says which edits the picture shows, and none when the last one is not in it', () => {
    const { service, handoff } = harness();
    const source = { pixels: picture(10, 10), width: 10, height: 10 };
    const canvas = {
      currentAssetId: A,
      lastRenderedXmp: 'exposure 1',
      frameHandoff: handoff,
      gpuPresent: { surface: source.pixels },
      canvasSvc: { paintedAspect: () => ({ w: 10, h: 10 }) },
      cropSession: { active: () => false },
      state: { adjustmentFor: () => () => ({}) },
      serializeForRender: () => 'exposure 2',
      xmpSerializer: { serialize: () => 'exposure 2' },
      shownExtent: () => ({ w: 40, h: 30 }),
    };
    // Still on its way, or failed: the canvas shows the edit before it.
    const shownNow = () => shownFrameOf(canvas as unknown as ImageCanvasComponent);
    expect(shownNow()?.edits).toBeNull();
    canvas.lastRenderedXmp = 'exposure 2';
    expect(shownNow()?.edits).toBe('exposure 2');

    // Closed before anything was drawn, the picture goes back as it came.
    service.hand(frame({ image: picture(10, 10), edits: 'exposure 1' }));
    handoff.open(A);
    handoff.leave({ ...shown, source: null });
    expect(service.claim(A, 'editor')?.edits).toBe('exposure 1');
  });
});
