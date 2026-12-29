import { describe, expect, it } from 'vitest';
import type { Crop } from '../../models/adjustment-model';
import { cropCut, type CropCut } from './image-canvas.crop-cut';

const crop = (angle: number, rect: Partial<Crop> = {}): Crop => ({
  top: 0.1,
  left: 0.25,
  bottom: 0.6,
  right: 0.75,
  angle,
  ...rect,
});

/** Where a point of the photo ends up in the result. */
function lands(cut: CropCut, x: number, y: number): [number, number] {
  const a = (cut.angle * Math.PI) / 180;
  const [dx, dy] = [x - cut.pivot.x, y - cut.pivot.y];
  // `+ 0` turns a -0 into 0.
  return [
    Math.round(cut.lands.x + dx * Math.cos(a) - dy * Math.sin(a)) + 0,
    Math.round(cut.lands.y + dx * Math.sin(a) + dy * Math.cos(a)) + 0,
  ];
}

describe('cropCut', () => {
  // The crop covers x 250-750 and y 80-480 of a 1000x800 photo. Each row says
  // where its top left corner lands, as the core's `rotate.rs` places it.
  it.each([
    [0, 500, 400, [0, 0]],
    [90, 400, 500, [400, 0]],
    [180, 500, 400, [500, 400]],
    [270, 400, 500, [0, 500]],
    [-90, 400, 500, [0, 500]],
    [450, 400, 500, [400, 0]],
    [359.995, 500, 400, [0, 0]],
    [89.995, 400, 500, [400, 0]],
  ])('cuts first, then turns, at %d degrees', (angle, width, height, corner) => {
    const cut = cropCut(crop(angle), 1000, 800);
    expect([cut.width, cut.height]).toEqual([width, height]);
    expect(lands(cut, 250, 80)).toEqual(corner);
  });

  it('turns the photo about its middle, then cuts, at any other angle', () => {
    const cut = cropCut(crop(89.9), 1000, 800);
    expect([cut.width, cut.height]).toEqual([500, 400]);
    expect(lands(cut, 500, 400)).toEqual([250, 320]);
  });

  it('cuts at whole pixels, and never to nothing', () => {
    const third = cropCut(crop(0, { left: 1 / 3, right: 2 / 3 }), 100, 100);
    expect([third.width, third.height]).toEqual([34, 50]);
    const sliver = cropCut(crop(0, { left: 0.999, right: 1 }), 100, 100);
    expect(sliver.width).toBe(1);
  });

  it('keeps the whole photo without a crop, or with one that makes no sense', () => {
    for (const none of [null, crop(0, { left: 0.8, right: 0.2 })]) {
      const cut = cropCut(none, 1000, 800);
      expect([cut.width, cut.height, ...lands(cut, 0, 0)]).toEqual([1000, 800, 0, 0]);
    }
  });
});
