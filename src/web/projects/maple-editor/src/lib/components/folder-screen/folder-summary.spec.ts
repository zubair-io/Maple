import { describe, expect, it } from 'vitest';
import { fileSize, folderSummary, tileDetail } from './folder-summary';

const photo = (size: number | undefined, day: string) =>
  ({ size, capturedAt: `${day}T10:00:00` }) as never;
const folder = (photoCount?: number) => ({ id: 'x', name: 'x', photoCount }) as never;

describe('folder summary', () => {
  it('counts, weighs and dates the photos', () => {
    const photos = [photo(100_000_000, '2026-03-07'), photo(175_000_000, '2026-03-08')];
    expect(folderSummary(photos, photos, [])).toBe('2 photos · 275 MB · 7–8 Mar');
    expect(folderSummary(photos, photos.slice(0, 1), [])).toBe('1 of 2 photos · 100 MB · 7 Mar');
    expect(folderSummary(photos, [], [])).toBe('No match in 2 photos');
  });

  it('leaves the size out until every file has been read', () => {
    const photos = [photo(undefined, '2026-03-07'), photo(5, '2026-03-07')];
    expect(folderSummary(photos, photos, [])).toBe('2 photos · 7 Mar');
  });

  it('says what a folder of folders holds', () => {
    expect(folderSummary([], [], [folder(3), folder(1)])).toBe('2 folders · 4 photos inside');
    expect(folderSummary([], [], [folder()])).toBe('1 folder');
    expect(folderSummary([], [], [])).toBe('');
  });

  it('says on a tile how many photos its folder holds', () => {
    expect([undefined, 0, 1, 2].map((n) => tileDetail(folder(n)))).toEqual([
      '',
      'Empty',
      '1 photo',
      '2 photos',
    ]);
  });

  it('writes sizes in the unit that reads best', () => {
    expect([900_000, 4_600_000, 1_250_000_000].map(fileSize)).toEqual(['900 KB', '5 MB', '1.3 GB']);
  });
});
