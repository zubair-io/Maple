import { describe, expect, it } from 'vitest';
import type { Asset } from '../../models/asset';
import { dayLayout, dayRows, justifiedLines } from './day-rows';

const photo = (id: string, day: string, extra: Partial<Asset> = {}): Asset =>
  ({
    id,
    filename: `${id}.dng`,
    aspectRatio: 1.5,
    flag: 'none',
    capturedAt: `${day}T10:00:00`,
    ...extra,
  }) as unknown as Asset;

const folder = (id: string) => ({ id, name: id, parentSourceId: 'root' }) as never;

describe('justifiedLines', () => {
  it('fills the width with every full line and covers each photo once', () => {
    const aspects = [1.5, 0.75, 1.5, 1.33, 0.66, 1.5, 1.5, 2.8, 1.5, 0.75];
    const lines = justifiedLines(aspects, 1000, 200, 4);
    expect(lines.flatMap(({ start, end }) => aspects.slice(start, end))).toEqual(aspects);
    for (const { start, end, height } of lines.slice(0, -1)) {
      const widths = aspects.slice(start, end).reduce((sum, a) => sum + a * height, 0);
      expect(widths + 4 * (end - start - 1)).toBeCloseTo(1000);
    }
  });

  it('grows the photos left at the end by half at most', () => {
    expect(justifiedLines([1.5], 1000, 200, 4)).toEqual([{ start: 0, end: 1, height: 300 }]);
    expect(justifiedLines([1.5, 1.5], 700, 200, 4)[0].height).toBeCloseTo(232);
  });
});

describe('dayRows', () => {
  const photos = [
    photo('a', '2026-03-07', { flag: 'pick' }),
    photo('b', '2026-03-07'),
    photo('c', '2026-03-08'),
  ];

  it('puts each day beside its photos on a wide grid', () => {
    const rows = dayRows([], photos, 1084, 140, true);
    expect(rows.map((row) => row.day)).toEqual([
      { name: 'sat 7', detail: 'March · 2 · 1 pick' },
      { name: 'sun 8', detail: 'March · 1' },
    ]);
    expect(rows.every((row) => row.kind === 'images' && row.gutter === 192)).toBe(true);
  });

  it('puts each day above its photos on a narrow grid', () => {
    const rows = dayRows([], photos, 353, 140, true);
    expect(rows.map((row) => row.kind).slice(0, 2)).toEqual(['day', 'images']);
    expect(rows.every((row) => !row.gutter)).toBe(true);
  });

  it('leaves room for the day when its photos are shorter than its name', () => {
    const [row] = dayRows([], [photo('a', '2026-03-07', { aspectRatio: 20 })], 700, 140, true);
    expect(row.height + row.spacingBelow).toBeGreaterThanOrEqual(80);
  });

  it('runs photos over the full width when days are off or unknown', () => {
    for (const rows of [
      dayRows([], photos, 1084, 140, false),
      dayRows([], [photo('a', '', { capturedAt: undefined })], 1084, 140, true),
    ]) {
      expect(rows.every((row) => !row.day && !row.gutter)).toBe(true);
    }
  });

  it('halves the folder tiles only where two do not fit', () => {
    const folders = [folder('x'), folder('y'), folder('z')];
    expect(dayRows(folders, [], 353, 140, true)[0]).toMatchObject({ tileWidth: 172.5 });
    expect(dayRows(folders, [], 550, 140, true)[0].tileWidth).toBeUndefined();
    expect(dayRows(folders, [], 353, 140, true)[0].items).toHaveLength(2);
  });

  it('scales the photos with the photo size', () => {
    expect(dayLayout(1200, 140).target).toBe(230);
    expect(dayLayout(1200, 70).target).toBe(115);
  });
});
