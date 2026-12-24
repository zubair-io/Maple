import { Injectable, inject, signal } from '@angular/core';
import {
  blobReader,
  readRawCaptureDates,
  type ByteRangeReader,
} from '../addressing/exif-capture-dates';
import { capturedAtFromExif } from '../addressing/captured-at';
import { FolderAccessService } from '../folder-access/folder-access.service';
import type { FolderEntry, MapleFolderHandle } from '../folder-access/folder-access.types';
import type { Asset, AssetId } from '../models/asset';
import { LibraryStore } from './library-store.service';
import { takenAt } from './photo-dates';
import { rafJpegOrWhole } from './raf-embedded-jpeg';
import { isSupportedRaw } from './raw-extensions';

const PARALLEL_READS = 8;

type FileFacts = Pick<Asset, 'size' | 'mtime' | 'capturedAt'>;

interface OpenedPhoto {
  id: AssetId;
  entry: FolderEntry;
}

/** What a local folder's files say about themselves, which listing the folder
 * does not: each photo's size and date, and how many photos a sub-folder
 * holds. Read after the folder is on screen, and published in one go. */
@Injectable({ providedIn: 'root' })
export class HostedFolderFacts {
  private readonly store = inject(LibraryStore);
  private readonly fs = inject(FolderAccessService);
  private readonly pending = signal<ReadonlySet<string>>(new Set());
  private readonly known = new Map<AssetId, FileFacts>();
  private generation = 0;

  /** False while a folder's dates are still being read. */
  datesKnown(folderId: string): boolean {
    return !this.pending().has(folderId);
  }

  /** A folder's photos with what an earlier visit read, so opening it again
   * shows its days at once. `load` still checks the files. */
  recall(photos: readonly Asset[]): Asset[] {
    const recalled = photos.map((photo) => ({ ...photo, ...this.known.get(photo.id) }));
    return photos.every((photo) => this.known.has(photo.id))
      ? recalled.sort(byTimeTaken)
      : recalled;
  }

  async load(
    folderId: string,
    photos: readonly OpenedPhoto[],
    children: readonly { id: string; handle: MapleFolderHandle }[],
  ): Promise<void> {
    const generation = ++this.generation;
    const recalled = photos.every(({ id }) => this.known.has(id));
    this.pending.set(new Set(recalled ? [] : [folderId]));
    const facts = new Map<AssetId, FileFacts>();
    try {
      await inParallel(photos, async ({ id, entry }) => {
        if (generation !== this.generation) return;
        const read = await this.readFacts(id, entry);
        if (read) facts.set(id, read);
      });
    } finally {
      if (generation === this.generation) {
        this.publish(folderId, facts);
        this.pending.set(new Set());
      }
    }
    await this.countChildren(children, generation);
  }

  /** The size and capture date of a photo imported as bytes. */
  async loadImported(id: AssetId, bytes: Uint8Array): Promise<void> {
    const size = bytes.byteLength;
    const reader: ByteRangeReader = {
      size,
      read: async (offset, length) => bytes.slice(offset, offset + length),
    };
    const capturedAt = await readCapturedAt(reader);
    this.publish('f-imported', new Map([[id, { size, ...(capturedAt ? { capturedAt } : {}) }]]));
  }

  private async readFacts(id: AssetId, entry: FolderEntry): Promise<FileFacts | null> {
    try {
      const file = await entry.getFile();
      const mtime = new Date(file.lastModified).toISOString();
      const before = this.known.get(id);
      if (before && before.size === file.size && before.mtime === mtime) return before;
      const capturedAt = await readCapturedAt(blobReader(file));
      const facts = { size: file.size, mtime, ...(capturedAt ? { capturedAt } : {}) };
      this.known.set(id, facts);
      return facts;
    } catch {
      // A file removed since the listing has no facts; its tile says so itself.
      return null;
    }
  }

  /** Adds the facts to the folder's photos and puts them in the order they
   * were taken, which is what "sort by date" shows. */
  private publish(folderId: string, facts: ReadonlyMap<AssetId, FileFacts>): void {
    if (facts.size === 0) return;
    this.store.assets.update((assets) => {
      const others = assets.filter((asset) => asset.folderId !== folderId);
      const dated = assets
        .filter((asset) => asset.folderId === folderId)
        .map((asset) => ({ ...asset, ...facts.get(asset.id) }));
      return [...others, ...dated.sort(byTimeTaken)];
    });
  }

  private async countChildren(
    children: readonly { id: string; handle: MapleFolderHandle }[],
    generation: number,
  ): Promise<void> {
    const counts = new Map<string, number>();
    await inParallel(children, async ({ id, handle }) => {
      if (generation !== this.generation) return;
      try {
        const entries = await this.fs.listEntries(handle);
        counts.set(id, entries.filter((e) => e.kind === 'file' && isSupportedRaw(e.name)).length);
      } catch {
        // An unreadable sub-folder keeps its tile without a count.
      }
    });
    if (generation !== this.generation || counts.size === 0) return;
    this.store.gridFolders.update((folders) =>
      folders.map((folder) =>
        counts.has(folder.id) ? { ...folder, photoCount: counts.get(folder.id) } : folder,
      ),
    );
  }
}

async function readCapturedAt(reader: ByteRangeReader): Promise<string | null> {
  try {
    const dates = await readRawCaptureDates(await rafJpegOrWhole(reader));
    return dates ? capturedAtFromExif({ ...dates }) : null;
  } catch {
    return null;
  }
}

/** Undated photos go last; photos taken in the same second keep name order. */
function byTimeTaken(a: Asset, b: Asset): number {
  const [left, right] = [takenAt(a) ?? '~', takenAt(b) ?? '~'];
  if (left !== right) return left < right ? -1 : 1;
  return a.filename.localeCompare(b.filename, undefined, { numeric: true });
}

async function inParallel<T>(items: readonly T[], run: (item: T) => Promise<void>): Promise<void> {
  const queue = items[Symbol.iterator]();
  const worker = async (): Promise<void> => {
    for (const item of queue) await run(item);
  };
  await Promise.all(Array.from({ length: Math.min(PARALLEL_READS, items.length) }, worker));
}
