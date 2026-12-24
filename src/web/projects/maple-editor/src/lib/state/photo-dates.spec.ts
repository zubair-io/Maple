import { describe, expect, it } from 'vitest';
import { dayGutter, daySpan, photoSpan, takenAt, takenDay } from './photo-dates';

describe('photo dates', () => {
  it('reads the camera clock as written, whatever zone it carries', () => {
    expect(takenAt({ capturedAt: '2026-03-07T23:30:00-08:00' })).toBe('2026-03-07T23:30:00');
    expect(takenDay({ capturedAt: '2026-03-07T23:30:00-08:00' })).toBe('2026-03-07');
  });

  it('falls back to the file time, and to nothing when there is none', () => {
    const noon = new Date(2026, 2, 9, 12, 0, 0);
    expect(takenDay({ mtime: noon.toISOString() })).toBe('2026-03-09');
    expect(takenAt({ mtime: 'not a date' })).toBeNull();
    expect(takenDay({})).toBeNull();
  });

  it('names a day for the gutter', () => {
    expect(dayGutter('2026-03-07')).toEqual({ name: 'sat 7', month: 'March' });
  });

  it('writes a span as short as it can be read', () => {
    expect(daySpan('2026-03-09', '2026-03-09')).toBe('9 Mar');
    expect(daySpan('2026-03-07', '2026-03-08')).toBe('7–8 Mar');
    expect(daySpan('2026-02-27', '2026-03-08')).toBe('27 Feb – 8 Mar');
    expect(daySpan('2025-12-31', '2026-01-01')).toBe('31 Dec 2025 – 1 Jan 2026');
  });

  it('spans only the photos that have a date', () => {
    const photos = [
      { capturedAt: '2026-03-08T10:00:00' },
      {},
      { capturedAt: '2026-03-07T10:00:00' },
    ];
    expect(photoSpan(photos as never)).toBe('7–8 Mar');
    expect(photoSpan([{}] as never)).toBeNull();
  });
});
