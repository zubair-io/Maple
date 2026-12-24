import { dayGutter, takenDay } from '../../state/photo-dates';
import type { Asset } from '../../models/asset';
import type { GridFolderItem } from '../../models/folder';
import {
  FOLDER_TILE_WIDTH,
  folderRows,
  type DayLabel,
  type GridItem,
  type GridRow,
} from './grid-rows';

const PHOTO_GAP = 4;
const TILE_GAP = 8;
const DAY_GAP = 24;
const TILES_GAP = 44;
const DAY_HEADING_HEIGHT = 44;
/** A day's name and its line beside the photos. */
const DAY_LABEL_HEIGHT = 80;
const LAST_LINE_GROWTH = 1.5;
const NARROW = 600;
const WIDE = 1063;
/** The thumb size a fresh browser starts with, which is Medium. */
const MEDIUM_THUMB = 140;

export interface DayLayout {
  /** Room for the day's name beside its photos; 0 puts it above them. */
  gutter: number;
  target: number;
}

export function dayLayout(width: number, thumbSize: number): DayLayout {
  const scale = thumbSize / MEDIUM_THUMB;
  if (width < NARROW) return { gutter: 0, target: 150 * scale };
  if (width < WIDE) return { gutter: 136, target: 200 * scale };
  return { gutter: 192, target: (width > 1100 ? 230 : 200) * scale };
}

/** Splits photos into lines that fill `width`. A line ends where its height
 * comes nearest to `target`; the photos left at the end grow to fill theirs,
 * up to half again as tall. */
export function justifiedLines(
  aspects: readonly number[],
  width: number,
  target: number,
  gap: number,
): { start: number; end: number; height: number }[] {
  const heightOf = (sum: number, count: number) => (width - gap * (count - 1)) / sum;
  const lines: { start: number; end: number; height: number }[] = [];
  let start = 0;
  while (start < aspects.length) {
    let end = start + 1;
    let sum = aspects[start];
    while (end < aspects.length && heightOf(sum, end - start) > target) sum += aspects[end++];
    const height = heightOf(sum, end - start);
    if (height > target) {
      lines.push({
        start,
        end: aspects.length,
        height: Math.min(height, target * LAST_LINE_GROWTH),
      });
      break;
    }
    const shorter = heightOf(sum - aspects[end - 1], end - 1 - start);
    const endsBefore = end - start > 1 && shorter - target < target - height;
    const line = endsBefore ? { start, end: end - 1, height: shorter } : { start, end, height };
    lines.push(line);
    start = line.end;
  }
  return lines;
}

interface DayGroup {
  day: DayLabel | null;
  assets: Asset[];
}

/** Runs of photos taken on one day, in the order given. */
function groupByDay(assets: readonly Asset[]): DayGroup[] {
  const groups: { key: string; assets: Asset[] }[] = [];
  for (const asset of assets) {
    const key = takenDay(asset) ?? '';
    const last = groups.at(-1);
    if (last?.key === key) last.assets.push(asset);
    else groups.push({ key, assets: [asset] });
  }
  return groups.map(({ key, assets: taken }) => ({
    day: key ? dayLabel(key, taken) : null,
    assets: taken,
  }));
}

function dayLabel(day: string, assets: readonly Asset[]): DayLabel {
  const { name, month } = dayGutter(day);
  const picks = assets.filter((asset) => asset.flag === 'pick').length;
  const picked = picks > 0 ? [`${picks} ${picks === 1 ? 'pick' : 'picks'}`] : [];
  return { name, detail: [month, `${assets.length}`, ...picked].join(' · ') };
}

function photoRows(group: DayGroup, width: number, { gutter, target }: DayLayout): GridRow[] {
  const lines = justifiedLines(
    group.assets.map((asset) => asset.aspectRatio),
    width - gutter,
    target,
    PHOTO_GAP,
  );
  const heading: GridRow[] =
    gutter === 0 && group.day
      ? [
          {
            kind: 'day',
            items: [],
            height: DAY_HEADING_HEIGHT,
            gap: 0,
            spacingBelow: 0,
            day: group.day,
          },
        ]
      : [];
  return [
    ...heading,
    ...lines.map(({ start, end, height }, i): GridRow => {
      const items = group.assets
        .slice(start, end)
        .map<GridItem>((asset) => ({ kind: 'image', asset }));
      const labelled = gutter > 0 && i === 0 && group.day !== null;
      const last = i === lines.length - 1;
      const below = last ? DAY_GAP : PHOTO_GAP;
      return {
        kind: 'images',
        items,
        height,
        gap: PHOTO_GAP,
        spacingBelow: labelled ? Math.max(below, DAY_LABEL_HEIGHT + below - height) : below,
        gutter,
        ...(labelled && group.day ? { day: group.day } : {}),
      };
    }),
  ];
}

/** The Transit 5.4 folder: tiles, then each day's photos with the day's name
 * beside them, or above them on a narrow grid. `byDay` off lays the photos
 * out in one run over the full width. */
export function dayRows(
  folders: readonly GridFolderItem[],
  assets: readonly Asset[],
  width: number,
  thumbSize: number,
  byDay: boolean,
): GridRow[] {
  const narrow = width < NARROW;
  const halves = width < 2 * FOLDER_TILE_WIDTH + TILE_GAP;
  const layout = dayLayout(width, thumbSize);
  const tiles = folderRows(folders, {
    perRow: halves
      ? 2
      : Math.max(1, Math.floor((width + TILE_GAP) / (FOLDER_TILE_WIDTH + TILE_GAP))),
    gap: TILE_GAP,
    sectionGap: assets.length > 0 ? (narrow ? TILE_GAP * 2 : TILES_GAP) : DAY_GAP,
    ...(halves ? { tileWidth: (width - TILE_GAP) / 2 } : {}),
  });
  const groups = byDay ? groupByDay(assets) : [{ day: null, assets: [...assets] }];
  const dated = groups.some((group) => group.day !== null);
  const photos = groups.flatMap((group) =>
    group.assets.length > 0
      ? photoRows(group, width, dated ? layout : { ...layout, gutter: 0 })
      : [],
  );
  return [...tiles, ...photos];
}
