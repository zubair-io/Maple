import type { Asset } from '../models/asset';

const WEEKDAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
const MONTHS = [
  'January',
  'February',
  'March',
  'April',
  'May',
  'June',
  'July',
  'August',
  'September',
  'October',
  'November',
  'December',
];

/** When a photo was taken, as the camera's clock read it, for sorting and
 * grouping: `2026-03-07T09:12:00`. Falls back to the file's own time here. */
export function takenAt(asset: Pick<Asset, 'capturedAt' | 'mtime'>): string | null {
  if (asset.capturedAt) return asset.capturedAt.slice(0, 19);
  if (!asset.mtime) return null;
  const time = new Date(asset.mtime);
  if (Number.isNaN(time.getTime())) return null;
  return new Date(time.getTime() - time.getTimezoneOffset() * 60_000).toISOString().slice(0, 19);
}

const ISO_DAY = /^\d{4}-\d{2}-\d{2}/;

/** The `YYYY-MM-DD` a photo was taken on. */
export function takenDay(asset: Pick<Asset, 'capturedAt' | 'mtime'>): string | null {
  return ISO_DAY.exec(takenAt(asset) ?? '')?.[0] ?? null;
}

const parts = (day: string): [number, number, number] => {
  const [year, month, date] = day.split('-').map(Number);
  return [year, month, date];
};

const weekdayOf = (day: string): string => {
  const [year, month, date] = parts(day);
  return WEEKDAYS[new Date(Date.UTC(year, month - 1, date)).getUTCDay()];
};

const short = (day: string): string => {
  const [, month, date] = parts(day);
  return `${date} ${MONTHS[month - 1].slice(0, 3)}`;
};

/** "sat 7" and "March", for a day's place beside its photos. */
export function dayGutter(day: string): { name: string; month: string } {
  const [, month, date] = parts(day);
  return {
    name: `${weekdayOf(day).slice(0, 3).toLowerCase()} ${date}`,
    month: MONTHS[month - 1],
  };
}

/** "Saturday 7 March", for one photo's own day. */
export function longDay(day: string): string {
  const [, month, date] = parts(day);
  return `${weekdayOf(day)} ${date} ${MONTHS[month - 1]}`;
}

/** `7–8 Mar`, with years only when the two days fall in different ones. */
export function daySpan(first: string, last: string): string {
  if (first === last) return short(first);
  const [year, month, date] = parts(first);
  const [lastYear, lastMonth] = parts(last);
  if (year !== lastYear) return `${short(first)} ${year} – ${short(last)} ${lastYear}`;
  if (month !== lastMonth) return `${short(first)} – ${short(last)}`;
  return `${date}–${short(last)}`;
}

/** The first and last day of a folder's photos, or null when none has one. */
export function photoSpan(assets: readonly Asset[]): string | null {
  const days = assets.flatMap((asset) => takenDay(asset) ?? []).sort();
  return days.length > 0 ? daySpan(days[0], days[days.length - 1]) : null;
}
