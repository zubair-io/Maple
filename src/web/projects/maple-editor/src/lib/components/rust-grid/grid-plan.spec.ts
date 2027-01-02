import { describe, expect, it } from 'vitest';
import type { Asset } from '../../models/asset';
import { dayRows } from '../asset-grid/day-rows';
import { FILTER_EMPTY_ROW, type GridItem, type GridRow } from '../asset-grid/grid-rows';
import {
  gridPlan,
  linesBetween,
  photoEndingAfter,
  photoStartingFrom,
  wantedPhotos,
} from './grid-plan';

const photo = (id: string, day = '2026-03-07'): Asset =>
  ({
    id,
    filename: id,
    aspectRatio: 1.5,
    flag: 'none',
    capturedAt: `${day}T10:00:00`,
  }) as unknown as Asset;
const folder = (id: string) => ({ id, name: id, parentSourceId: 'root' }) as never;
const widthOf = (item: GridItem, row: GridRow) =>
  item.kind === 'folder' ? (row.tileWidth ?? 180) : item.asset.aspectRatio * row.height;

describe('gridPlan', () => {
  it('keeps the folders above the photos and counts the photos from there', () => {
    const rows = dayRows([folder('x')], [photo('a'), photo('b')], 1084, 140, true);
    const plan = gridPlan(rows, widthOf);
    expect(plan.head).toBe(rows[0].height + rows[0].spacingBelow);
    expect(plan.photos.map(({ id }) => id)).toEqual(['a', 'b']);
    expect(plan.rects[0]).toBe(rows[1].gutter);
    expect(plan.rects[1]).toBe(0);
    expect(plan.rects[4]).toBeCloseTo((rows[1].gutter ?? 0) + plan.rects[2] + rows[1].gap);
    const pieces = plan.lines.flatMap((line) => line.pieces);
    expect(pieces.map(({ kind }) => kind)).toEqual(['folder', 'day', 'photo', 'photo']);
    expect(pieces[2].place.y).toBe(plan.head);
  });

  it('counts a heading on a narrow grid as part of the photos', () => {
    const rows = dayRows([], [photo('a')], 400, 140, true);
    const plan = gridPlan(rows, widthOf);
    expect(plan.head).toBe(0);
    expect(plan.rects[1]).toBe(rows[0].height + rows[0].spacingBelow);
  });

  it('holds only the empty state when a filter hides every photo', () => {
    const plan = gridPlan([FILTER_EMPTY_ROW], widthOf);
    expect(plan.photos).toEqual([]);
    expect(plan.height).toBe(FILTER_EMPTY_ROW.height);
  });
});

describe('what shows of a plan', () => {
  const photos = Array.from({ length: 30 }, (_, at) => photo(`p${at}`));
  const rows = photos.map<GridRow>((asset) => ({
    kind: 'images',
    items: [{ kind: 'image', asset }],
    height: 90,
    gap: 0,
    spacingBelow: 10,
  }));
  const plan = gridPlan(rows, widthOf);

  it('finds the lines and photos a range touches', () => {
    expect(linesBetween(plan, 250, 450).map((line) => line.top)).toEqual([200, 300, 400]);
    expect([photoEndingAfter(plan, 250), photoStartingFrom(plan, 450)]).toEqual([2, 5]);
    expect(photoEndingAfter(plan, 5000)).toBe(plan.photos.length);
  });

  it('wants what is on screen, then ahead, then behind with the nearest first', () => {
    const ids = wantedPhotos(photos, 10, 12).map(({ id }) => id);
    expect(ids).toEqual(['p10', 'p11', 'p12', 'p13', 'p9', 'p8']);
    expect(wantedPhotos(photos, 29, 30).map(({ id }) => id)).toEqual(['p29', 'p28']);
  });
});
