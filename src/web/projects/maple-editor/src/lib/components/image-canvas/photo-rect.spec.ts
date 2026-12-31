import { describe, expect, it, vi } from 'vitest';
import { fitFootprint, footprintOnCanvas } from '../crop-overlay/crop-geometry';
import { computeEffectivePx, computeViewportTargetLongEdge } from './image-canvas.draw2d';
import { photoRect, samePlace, sizeToFitBy, type PhotoRect, type PhotoSize } from './photo-rect';

const edges = ({ left, top, width, height }: PhotoRect) => [left, top, left + width, top + height];

const FRAMES = [
  { w: 1024, h: 768 },
  { w: 1025, h: 768 },
  { w: 1280, h: 801 },
  { w: 1281, h: 801 },
];
const PHOTOS = [
  { w: 3000, h: 2000 },
  { w: 2000, h: 3000 },
  { w: 4032, h: 3024 },
  { w: 5472, h: 3648 },
];
const CASES = [1, 1.5, 2].flatMap((dpr) =>
  FRAMES.flatMap((frame) => PHOTOS.map((photo) => ({ dpr, frame, photo }))),
);

describe('photoRect', () => {
  it.each(CASES)('puts every edge on a device pixel, $dpr× $frame $photo', (at) => {
    const { dpr, frame, photo } = at;
    const scale = Math.min(frame.w / photo.w, frame.h / photo.h);
    const x = (frame.w - photo.w * scale) / 2;
    const y = (frame.h - photo.h * scale) / 2;
    const exact = [x, y, frame.w - x, frame.h - y];
    edges(photoRect({ ...at, scale: 'fit' })).forEach((edge, i) => {
      expect(edge * dpr).toBeCloseTo(Math.round(edge * dpr), 9);
      // Half a pixel for the place, and half of what rounding the size took.
      expect(Math.abs(edge - exact[i]!) * dpr).toBeLessThanOrEqual(0.75 + 1e-9);
    });
  });

  it.each([1, 1.5, 2])('keeps 100% at one photo pixel to a device pixel, at %d×', (dpr) => {
    const frame = { w: 1024, h: 769 };
    for (const photo of [
      { w: 4031, h: 3023 },
      { w: 6000, h: 4001 },
    ])
      for (const pan of [0, 0.1, 1 / 3, 0.5, 17.25]) {
        const at = { x: pan, y: -pan };
        const { width, height } = photoRect({ photo, frame, dpr, scale: 1 / dpr, pan: at });
        expect(width * dpr).toBeCloseTo(photo.w, 9);
        expect(height * dpr).toBeCloseTo(photo.h, 9);
      }
  });

  it('never moves an edge backwards while the zoom grows', () => {
    const at = { photo: { w: 3000, h: 2000 }, frame: { w: 1025, h: 767 }, dpr: 2 };
    let last = edges(photoRect({ ...at, scale: 0.35 }));
    for (let scale = 0.35; scale < 1; scale += 0.0007) {
      const now = edges(photoRect({ ...at, scale }));
      expect(now[0]! <= last[0]! && now[1]! <= last[1]!).toBe(true);
      expect(now[2]! >= last[2]! && now[3]! >= last[3]!).toBe(true);
      last = now;
    }
  });
});

/** The size of the editor's render: the core's `downsample_long_edge` at the canvas's target. */
function renderSize(photo: PhotoSize, target: number): PhotoSize {
  return photo.w >= photo.h
    ? { w: target, h: Math.round(photo.h * (target / photo.w)) }
    : { w: Math.round(photo.w * (target / photo.h)), h: target };
}

describe("the editor's render at fit", () => {
  const shapes: PhotoSize[] = [
    { w: 12288, h: 8192 }, // 3:2
    { w: 4032, h: 3024 }, // 4:3
    { w: 4224, h: 2376 }, // 16:9
    { w: 8192, h: 5464 },
    { w: 6048, h: 4024 },
  ];
  const photos = [...shapes, ...shapes.map(({ w, h }) => ({ w: h, h: w }))];

  /** Windows whose long side the photo spans. A wider one has always rendered at
   *  its own width, larger than the photo is shown. */
  function* windows(photo: PhotoSize): Generator<PhotoSize> {
    const [longer, shorter] = [Math.max(photo.w, photo.h), Math.min(photo.w, photo.h)];
    for (let long = 700; long <= 2600; long += 2) {
      const from = Math.max(500, Math.ceil((long * shorter) / longer));
      for (let short = from; short <= Math.min(long, 1500); short += 7)
        yield photo.w > photo.h ? { w: long, h: short } : { w: short, h: long };
    }
  }

  it.each([1, 1.5, 2])('is drawn one to one at every window size, at %d×', (dpr) => {
    vi.stubGlobal('devicePixelRatio', dpr);
    for (const photo of photos) {
      const frames = [...windows(photo)];
      expect(frames.length).toBeGreaterThan(10_000);
      const off = frames.filter((frame) => {
        const box = photoRect({ photo, frame, dpr, scale: 'fit' });
        const render = renderSize(photo, computeViewportTargetLongEdge(frame.w, frame.h)!);
        return (
          Math.abs(box.width * dpr - render.w) > 1e-9 ||
          Math.abs(box.height * dpr - render.h) > 1e-9
        );
      });
      expect(off).toEqual([]);
    }
    vi.unstubAllGlobals();
  });
});

describe('sizeToFitBy', () => {
  const frame = { w: 1024, h: 768 };
  const photo = { w: 3000, h: 2000 };

  it('keeps the place a preview was shown at when the photo lands', () => {
    // 512 × 341.33, rounded: 682 rows here, where the photo takes 683.
    const preview = { w: 512, h: 341 };
    const at = (size: typeof photo) => photoRect({ photo: size, frame, dpr: 1, scale: 'fit' });
    expect(edges(at(preview))).not.toEqual(edges(at(photo)));
    expect(sizeToFitBy(photo, preview, frame, 1)).toBe(preview);
  });

  it('lets a real change of shape through', () => {
    expect(sizeToFitBy(photo, { w: 1024, h: 768 }, frame, 1)).toBe(photo);
    expect(sizeToFitBy(photo, null, frame, 1)).toBe(photo);
  });
});

describe('what is drawn over the photo', () => {
  it.each(CASES)('lies on the photo, $dpr× $frame $photo', ({ dpr, frame, photo }) => {
    const canvas = computeEffectivePx('fit', photo.w, photo.h, frame.w, frame.h, { dpr });
    const own = fitFootprint(frame.w, frame.h, photo.w, photo.h, dpr);
    const { left, top, canvasW: width, canvasH: height } = canvas;
    expect(own).toEqual({ left, top, width, height });
  });

  it('follows the photo where it kept the place of its preview', () => {
    const canvas = computeEffectivePx('fit', 512, 341, 1024, 768, { dpr: 1 });
    const own = fitFootprint(1024, 768, 3000, 2000, 1);
    expect(own.height).not.toBe(canvas.canvasH);
    expect(footprintOnCanvas(own, canvas, 1)).toMatchObject({
      top: canvas.top,
      height: canvas.canvasH,
    });
  });

  it('does not follow a picture of another shape, such as one still cropped', () => {
    const canvas = computeEffectivePx('fit', 2000, 2000, 1024, 768, { dpr: 1 });
    const own = fitFootprint(1024, 768, 3000, 2000, 1);
    expect(footprintOnCanvas(own, canvas, 1)).toBe(own);
    expect(footprintOnCanvas(own, null, 1)).toBe(own);
  });

  it('counts a device pixel, not a CSS one', () => {
    const a = { left: 0, top: 0, width: 100, height: 100 };
    const b = { ...a, height: 101 };
    expect([samePlace(a, b, 1), samePlace(a, b, 2)]).toEqual([true, false]);
  });
});
