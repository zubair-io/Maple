import type { Asset } from '../../models/asset';
import type { GridFolderItem } from '../../models/folder';
import { photoSpan } from '../../state/photo-dates';

const counted = (count: number, noun: string): string =>
  `${count} ${noun}${count === 1 ? '' : 's'}`;

export function fileSize(bytes: number): string {
  const megabytes = bytes / 1_000_000;
  if (megabytes >= 1000) return `${(megabytes / 1000).toFixed(1)} GB`;
  return megabytes >= 1 ? `${megabytes.toFixed(0)} MB` : `${(bytes / 1000).toFixed(0)} KB`;
}

/** What a folder tile says under the folder's name. Nothing until its photos
 * have been counted. */
export function tileDetail(folder: GridFolderItem): string {
  if (folder.photoCount === undefined) return '';
  return folder.photoCount === 0 ? 'Empty' : counted(folder.photoCount, 'photo');
}

function foldersHeld(folders: readonly GridFolderItem[]): string {
  if (folders.length === 0) return '';
  const inside = folders.reduce((sum, folder) => sum + (folder.photoCount ?? 0), 0);
  const held = counted(folders.length, 'folder');
  return inside > 0 ? `${held} · ${counted(inside, 'photo')} inside` : held;
}

function totalSize(assets: readonly Asset[]): string[] {
  return assets.every((asset) => asset.size !== undefined)
    ? [fileSize(assets.reduce((sum, asset) => sum + (asset.size ?? 0), 0))]
    : [];
}

/** "5 photos · 275 MB · 7–8 Mar", "3 of 20 photos · …", or what a folder of
 * folders holds. The words match the Windows and Linux app (`title_row.rs`). */
export function folderSummary(
  all: readonly Asset[],
  shown: readonly Asset[],
  folders: readonly GridFolderItem[],
): string {
  if (all.length === 0) return foldersHeld(folders);
  if (shown.length === 0) return `No match in ${counted(all.length, 'photo')}`;
  const count =
    shown.length === all.length
      ? counted(all.length, 'photo')
      : `${shown.length} of ${counted(all.length, 'photo')}`;
  const span = photoSpan(shown);
  return [count, ...totalSize(shown), ...(span ? [span] : [])].join(' · ');
}
