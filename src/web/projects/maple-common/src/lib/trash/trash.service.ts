// TrashService — the concrete `TrashCapability` (#2652). Owns:
//   - per-library trash counts for the sidebar badge (`countByLibrary`)
//   - the Trash panel's open/closed state (`panelOpen` / `panelLibraryId` /
//     `panelLibraryLabel` — read directly, not through the capability
//     interface, by the Self-Hosted-only host that mounts
//     `TrashPanelComponent`; see `trash-capability.ts`'s module doc)
//   - the grid multi-select "send to Trash" queue (`trashAssets`)
//
// NOT injected directly by `asset-grid`/`folder-tree` — see
// `trash-capability.ts`'s module doc for why they depend on
// `TrashCapability`/`TRASH_CAPABILITY` instead, and why importing this
// class only from `provideSelfHostedWorkspace()` (and the Self Hosted app)
// is what keeps `TrashApiService`'s asset/folder routes out of Hosted's
// static bundle.
//
// A RAW+JPEG stack (#5050) is one queue item and one tile in the summary:
// the RAW is trashed first and the JPEG only if the RAW went, so a RAW that
// fails keeps its whole tile in place.

import { Injectable, inject, signal } from '@angular/core';
import { Observable, firstValueFrom, map, of, switchMap } from 'rxjs';
import { BunApiBackendService } from '../api/bun-api-backend.service';
import { FolderCrudService } from '../api/folder-crud.service';
import { TrashApiService } from '../api/trash-api.service';
import { parseAddress } from '../addressing/maple-address';
import { LibraryStateService } from '../state/library-state.service';
import type { AssetId } from '../models/asset';
import { stackTiles, type StackTile } from '../models/asset-stack';
import { StackPairOpsService } from '../stack/stack-pair-ops.service';
import { errorMessage } from '@maple-ui/util';
import type { TrashCapability } from '../workspace/capabilities/trash-capability';
import type {
  TrashAssetsSummary,
  TrashCount,
  TrashDeleteOutcome,
  TrashItemFailure,
} from '../workspace/capabilities/trash.types';

/** Page size for the sidebar-badge count fetch — large enough that most
 * libraries' trash fits in one page (an exact count), small enough to stay
 * a cheap request. Reuses the same `listTrash` the panel's first page
 * calls; not a dedicated count endpoint (none exists server-side). */
const COUNT_PAGE_SIZE = 100;

@Injectable({ providedIn: 'root' })
export class TrashService implements TrashCapability {
  private readonly api = inject(TrashApiService);
  // Only used by `resolveApiAssetId` below, to turn a grid selection's
  // `slug:relPath` address into the server id `TrashApiService.deleteAsset`
  // requires (#2841). Same precedent as `BatchRenameService`: injected
  // directly rather than routed through `TrashApiService`, because
  // `TrashService` (unlike `TrashApiService`) is already wired up only from
  // Self Hosted's composition root (`provideSelfHostedWorkspace()` — see
  // file header), so this can't leak `BunApiBackendService`'s
  // `/assets/by-address` route into Hosted's bundle the way adding it to
  // the always-eager `TrashApiService` could.
  private readonly bunApi = inject(BunApiBackendService);
  private readonly pairOps = inject(StackPairOpsService);
  private readonly folderCrud = inject(FolderCrudService);
  private readonly state = inject(LibraryStateService);

  readonly available = signal(true);

  // ── Sidebar badge counts ────────────────────────────────────────────────

  private readonly counts = signal<Record<string, TrashCount>>({});
  readonly countByLibrary = this.counts.asReadonly();
  private readonly countsLoading = new Set<string>();

  ensureCountLoaded(libraryId: string): void {
    if (this.counts()[libraryId] !== undefined || this.countsLoading.has(libraryId)) return;
    this.countsLoading.add(libraryId);
    this.api.listTrash(libraryId, null, COUNT_PAGE_SIZE).subscribe({
      next: (page) => {
        this.countsLoading.delete(libraryId);
        this.counts.update((prev) => ({
          ...prev,
          [libraryId]: { count: page.items.length, capped: page.nextCursor !== null },
        }));
      },
      error: () => {
        this.countsLoading.delete(libraryId);
        // Leave uncounted — the badge just stays absent for this library
        // until something (a panel open, a mutation) retries.
      },
    });
  }

  /** Re-fetch a library's count after a mutation (restore/delete) changed
   * it — clears the cached value first so `ensureCountLoaded` doesn't treat
   * the stale entry as already-loaded. */
  private invalidateCount(libraryId: string): void {
    this.counts.update((prev) => {
      const { [libraryId]: _removed, ...rest } = prev;
      return rest;
    });
    this.ensureCountLoaded(libraryId);
  }

  // ── Panel state ──────────────────────────────────────────────────────────
  // Read directly by `self-hosted-browse-content.component.ts` — see the
  // file header.

  readonly panelOpen = signal(false);
  readonly panelLibraryId = signal<string | null>(null);
  readonly panelLibraryLabel = signal('');

  open(libraryId: string, libraryLabel: string): void {
    this.panelLibraryId.set(libraryId);
    this.panelLibraryLabel.set(libraryLabel);
    this.panelOpen.set(true);
  }

  closePanel(): void {
    this.panelOpen.set(false);
    this.panelLibraryId.set(null);
    this.panelLibraryLabel.set('');
  }

  /** Called by `TrashPanelComponent` after any mutation (restore, folder
   * restore, permanent delete) so the sidebar badge stays in sync with what
   * the panel just showed happening. */
  notifyLibraryMutated(libraryId: string): void {
    this.invalidateCount(libraryId);
  }

  // ── Grid multi-select "send to Trash" ───────────────────────────────────

  private readonly _busy = signal(false);
  readonly busy = this._busy.asReadonly();
  private readonly _resultSummary = signal<TrashAssetsSummary | null>(null);
  readonly resultSummary = this._resultSummary.asReadonly();

  /** Resolve a grid selection id to the server id `TrashApiService.deleteAsset`
   * requires. The grid's `Asset.id` is a `slug:relPath` address rather than
   * a server id (see `BunApiBackendService.getAssetDetailsByAddress`);
   * `runTrashQueue` below is the only
   * caller of `deleteAsset` that ever sees one — the Trash panel's own
   * restore/purge flows (`TrashPanelComponent`) already pass genuine server
   * ids straight from the server's trash listing, so those never route
   * through here. Same address detection `BunApiBackendService
   * .withResolvedAssetId` uses: a `:` only ever appears in the
   * `slug:relPath` form, never in a server ID hex string. */
  private resolveApiAssetId(assetId: AssetId): Observable<string> {
    return assetId.includes(':')
      ? this.bunApi.getAssetDetailsByAddress(assetId).pipe(map(({ id }) => id))
      : of(assetId);
  }

  trashAssets(assetIds: AssetId[], sourceFolderId: string, folderIds: string[] = []): void {
    if (this._busy() || (assetIds.length === 0 && folderIds.length === 0)) return;
    this._busy.set(true);
    this._resultSummary.set(null);
    // Every loaded asset, not only the open folder's: the tile's companion is
    // read off the asset wherever the selection came from.
    void this.runTrashQueue(stackTiles(assetIds, this.state.assets()), sourceFolderId, folderIds);
  }

  /** Same registered-library lookup `folder-tree-crud.component.ts`'s
   * `resolveLibraryId` uses — `/folders/:id/*` routes address the library
   * by its server id, not the slug the grid's addresses carry. */
  private resolveLibraryId(nodeId: string): string | null {
    const { slug } = parseAddress(nodeId);
    const folder = this.state.registeredFolders().find((f) => f.slug === slug || f.id === slug);
    return folder?.id ?? null;
  }

  /** Trash one live asset. Returns `null` on success, or the per-item
   * failure to report.
   *
   * `intent: 'trash'` (#2749) — this queue only ever means "send a live
   * asset to Trash." A 409 here means the asset was ALREADY trashed by
   * something else since the grid's listing was fetched; that's the goal
   * already achieved, not a failure, so it's recorded as `alreadyTrashed`
   * rather than lumped in with a real network/server error. */
  private async trashOneAsset(
    assetId: AssetId,
    filename: string,
    companionId?: AssetId,
  ): Promise<TrashItemFailure | null> {
    try {
      const outcome = await firstValueFrom(
        this.resolveApiAssetId(assetId).pipe(
          switchMap((apiId) =>
            companionId
              ? this.resolveApiAssetId(companionId).pipe(
                  switchMap((companionApiId) =>
                    this.api.deleteAsset(apiId, 'trash', companionApiId),
                  ),
                )
              : this.api.deleteAsset(apiId, 'trash'),
          ),
        ),
      );
      if (outcome.kind === 'ok') return null;
      return {
        assetId,
        filename,
        reason: 'Already in Trash — trashed by something else in the meantime.',
        alreadyTrashed: true,
      };
    } catch (err) {
      return { assetId, filename, reason: errorMessage(err) };
    }
  }

  /** Trash one grid sub-folder (#2976) — recursive, via
   * `POST /folders/:id/trash-folder`. Returns `null` on full success, or
   * the per-item failure. The server returns a per-asset
   * `FolderBatchSummary`; a folder whose subtree partially failed is
   * reported as a failure (with the server's counts) rather than
   * double-counted as both trashed and failed. */
  private async trashOneFolder(folderId: string): Promise<TrashItemFailure | null> {
    const relPath = parseAddress(folderId).relPath;
    const name = relPath.split('/').pop() ?? relPath;
    const libraryId = this.resolveLibraryId(folderId);
    if (!libraryId) {
      return {
        assetId: folderId,
        filename: name,
        reason: 'Could not resolve this library — try reloading.',
      };
    }
    try {
      const summary = await new Promise<{ total: number; failed: number }>((resolve, reject) => {
        this.folderCrud.trashFolder(libraryId, relPath).subscribe({ next: resolve, error: reject });
      });
      if (summary.failed === 0) return null;
      return {
        assetId: folderId,
        filename: name,
        reason: `${summary.failed} of ${summary.total} item(s) in "${name}" could not be moved to Trash.`,
      };
    } catch (err) {
      return { assetId: folderId, filename: name, reason: errorMessage(err) };
    }
  }

  /** Drop everything that actually left the folder from the selection so
   * the toolbar count doesn't keep counting items the refreshed listing no
   * longer shows. Real failures stay selected (the item is still there);
   * `alreadyTrashed` conflicts are pruned too — the goal state was already
   * reached, the item is gone either way. */
  private pruneTrashedFromSelection(
    assetIds: AssetId[],
    folderIds: string[],
    failed: TrashItemFailure[],
  ): void {
    const stillPresent = new Set(failed.filter((f) => !f.alreadyTrashed).map((f) => f.assetId));
    const prune = (prev: ReadonlySet<string>, ids: string[]): Set<string> => {
      const next = new Set(prev);
      for (const id of ids) if (!stillPresent.has(id)) next.delete(id);
      return next;
    };
    this.state.selectedAssetIds.update((prev) => prune(prev, assetIds));
    this.state.selectedFolderIds.update((prev) => prune(prev, folderIds));
  }

  /** Trash one tile: one pair request when the server supports it. A pair
   * 409 does not say which half is already in Trash, so it falls back to
   * per-member trashes, which finish whichever half is still live. */
  private async trashOneTile(tile: StackTile): Promise<TrashItemFailure | null> {
    if (tile.companion) {
      const supported = await firstValueFrom(this.pairOps.supported()).catch(() => false);
      if (supported) {
        const pair = await this.trashOneAsset(tile.id, tile.filename, tile.companion.id);
        if (!pair?.alreadyTrashed) return pair;
      }
    }
    return this.trashTileMembers(tile);
  }

  /** The RAW, then its JPEG only if the RAW left the folder. */
  private async trashTileMembers(tile: StackTile): Promise<TrashItemFailure | null> {
    const failure = await this.trashOneAsset(tile.id, tile.filename);
    if (!tile.companion || (failure && !failure.alreadyTrashed)) return failure;
    const companion = await this.trashOneAsset(tile.companion.id, tile.companion.filename);
    if (!companion || companion.alreadyTrashed) return failure;
    // Keyed on the JPEG: it is the file still in the folder, so the RAW's
    // id is pruned from the selection like any trashed asset.
    return {
      assetId: tile.companion.id,
      filename: tile.filename,
      reason: `${tile.filename} was moved to Trash, but its JPEG ${tile.companion.filename} was not: ${companion.reason}`,
    };
  }

  private async runTrashQueue(
    tiles: StackTile[],
    sourceFolderId: string,
    folderIds: string[] = [],
  ): Promise<void> {
    const failed: TrashItemFailure[] = [];
    for (const tile of tiles) {
      const failure = await this.trashOneTile(tile);
      if (failure) failed.push(failure);
    }
    for (const folderId of folderIds) {
      const failure = await this.trashOneFolder(folderId);
      if (failure) failed.push(failure);
    }
    const assetIds = tiles.map((tile) => tile.id);
    const total = assetIds.length + folderIds.length;
    this._busy.set(false);
    this._resultSummary.set({ total, trashed: total - failed.length, failed });
    this.pruneTrashedFromSelection(assetIds, folderIds, failed);
    // Re-pull the source folder's listing regardless of outcome — covers
    // both the assets that trashed successfully AND the `alreadyTrashed`
    // conflicts, whose local view was already stale by definition.
    this.state.refreshFolderListing(sourceFolderId);
    // Trashed folders disappear from the sidebar tree too, not just the grid.
    if (folderIds.length > 0) this.state.loadFolderTree();
    // `currentRegisteredFolder()` reads off `selectedSourceId`, not the
    // `sourceFolderId` this batch trashed — correct in practice since a
    // grid multi-select trash always operates on whatever folder is
    // currently open, but if a future caller diverges this simply skips
    // the badge refresh rather than mis-attributing a count to the wrong
    // library.
    const library = this.state.currentRegisteredFolder();
    if (library) this.invalidateCount(library.id);
  }

  dismissSummary(): void {
    this._resultSummary.set(null);
  }
}
