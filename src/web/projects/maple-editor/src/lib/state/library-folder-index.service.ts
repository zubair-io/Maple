// Folder index — the debounced `.maple/index.json` mirror of a local folder's culling state.
// Split from LibraryFetch, which delegates here.

import { DestroyRef, Injectable, effect, inject } from '@angular/core';
import { LibrarySlugRegistry } from '../addressing/library-slug-registry';
import { MapleCacheService } from '../maple-cache/maple-cache.service';
import type { IndexedAsset } from '../maple-cache/maple-cache.types';
import { sha256Prefix16 } from '../maple-cache/sha';
import type { AssetId } from '../models/asset';
import { hostedFolderSlug } from './hosted-folder-slug';
import { LibraryStore } from './library-store.service';

@Injectable({ providedIn: 'root' })
export class LibraryFolderIndex {
  private readonly store = inject(LibraryStore);
  private readonly mapleCache = inject(MapleCacheService);
  private readonly slugRegistry = inject(LibrarySlugRegistry);

  private _indexWriteTimer: ReturnType<typeof setTimeout> | null = null;
  private readonly _indexWrites = new Set<Promise<void>>();

  private _isDestroyed = false;

  constructor() {
    inject(DestroyRef).onDestroy(() => {
      this._isDestroyed = true;
      if (this._indexWriteTimer) clearTimeout(this._indexWriteTimer);
      this._indexWriteTimer = null;
    });
    // Debounced index write: re-fires 500ms after the last culling change.
    effect(() => {
      const assets = this.store.assets();
      const folder = this.store.currentFolder();
      // Access assets to ensure signal dependency is tracked.
      void assets;
      if (!folder?.write) return;
      this._scheduleIndexWrite();
    });
  }

  private _scheduleIndexWrite(): void {
    if (this._isDestroyed) return;
    if (this._indexWriteTimer) clearTimeout(this._indexWriteTimer);
    this._indexWriteTimer = setTimeout(() => {
      this._indexWriteTimer = null;
      if (this._isDestroyed) return;
      this._startIndexWrite();
    }, 500);
  }

  private _startIndexWrite(): void {
    if (this._isDestroyed) return;
    const write = this._writeIndex();
    this._indexWrites.add(write);
    void write.then(
      () => this._indexWrites.delete(write),
      (error: unknown) => {
        this._indexWrites.delete(write);
        console.warn('LibraryFetch: failed to prepare the folder index', error);
      },
    );
  }

  /** Close actual index streams before relinquishing an owned folder (#4287). */
  async flushPendingIndexWrites(): Promise<void> {
    const failures: unknown[] = [];
    while (this._indexWriteTimer !== null || this._indexWrites.size > 0) {
      if (this._indexWriteTimer !== null) {
        clearTimeout(this._indexWriteTimer);
        this._indexWriteTimer = null;
        if (!this._isDestroyed) this._startIndexWrite();
      }
      for (const result of await Promise.allSettled(this._indexWrites)) {
        if (result.status === 'rejected') failures.push(result.reason);
      }
    }
    if (failures.length > 0) {
      throw new AggregateError(failures, 'Folder index writes failed after all streams settled');
    }
  }

  // Complexity is pre-existing and out of scope for #2976 (which touched
  // only `openSelfHostedSubfolder` in this file) — same inherited-finding
  // reasoning as browse-shell.component.ts's onKeydown suppression (#2293).
  // fallow-ignore-next-line complexity
  private async _writeIndex(): Promise<void> {
    if (this._isDestroyed) return;
    const folder = this.store.currentFolder();
    if (!folder?.write || !this.store.folderIndex) return;

    // Rebuild the index from current signal state.
    let index = this.mapleCache.emptyIndex();
    const openFolderId = this.store.currentFolderId;
    const folderSlug = await hostedFolderSlug(this.slugRegistry, folder);
    if (this.store.currentFolder() !== folder) return;
    const folderId = openFolderId ?? `f-${folderSlug}`;
    const assets = this.store.assets().filter((a) => a.folderId === folderId);

    for (const asset of assets) {
      const sha = await sha256Prefix16(asset.filename);
      const existing = this.store.folderIndex.assets.find((a) => a.filename === asset.filename);
      const record: IndexedAsset = {
        filename: asset.filename,
        size: existing?.size ?? 0,
        mtime: existing?.mtime ?? 0,
        sha256Prefix: sha,
        thumbPath: existing?.thumbPath,
        previewPath: existing?.previewPath,
        culling: {
          rating: asset.rating || undefined,
          flag: (asset.flag !== 'unflagged' ? asset.flag : undefined) as
            | 'pick'
            | 'reject'
            | undefined,
          colorLabel: asset.colorLabel ?? undefined,
        },
      };
      index = this.mapleCache.patchAssetInIndex(index, record);
    }

    this.store.folderIndex = index;
    await this.mapleCache.writeIndex(folder, index);
  }

  /**
   * Update the in-memory index entry with the sha + thumb path for an asset.
   * Called after writing a thumbnail.
   */
  async updateIndexThumb(assetId: AssetId): Promise<void> {
    if (!this.store.folderIndex) return;
    const asset = this.store.findAsset(assetId);
    if (!asset) return;
    const patch: IndexedAsset = {
      filename: asset.filename,
      size: 0,
      mtime: 0,
      sha256Prefix: await sha256Prefix16(asset.filename),
      thumbPath: `./thumbs/${asset.filename}.avif`,
    };
    this.store.folderIndex = this.mapleCache.patchAssetInIndex(this.store.folderIndex, patch);
  }
}
