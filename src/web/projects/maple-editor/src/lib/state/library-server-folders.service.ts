// Server-backed folders — the registered-library list, opening a library or a directory inside
// one, and applying its listing to the store. Split from LibraryFetch, which delegates here.

import type { HttpErrorResponse } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { TypedStorage } from '@maple-ui/util';
import type { FolderListing } from '../addressing/library-source';
import { formatAddress, parseAddress, type MapleAddress } from '../addressing/maple-address';
import type { Asset, AssetId } from '../models/asset';
import type { GridFolderItem } from '../models/folder';
import type { ApiFolder } from '../workspace/server-library-io';
import { SERVER_LIBRARY_IO } from '../workspace/server-library-io';
import { BrowsePreferencesService } from './browse-preferences.service';
import { assetsEqualForRender, selfHostedAssetFromImage } from './library-fetch.asset-mapping';
import { LibrarySelection } from './library-selection.service';
import { LibraryServerTree } from './library-server-tree.service';
import { LibraryStatusService } from './library-status.service';
import { LibraryStore } from './library-store.service';
import { mergePreservingRefs } from './merge-by-id';

/**
 * localStorage key for the Self-Hosted last-selected source id.
 *
 * Single source of truth: `LibraryServerFolders._selectInitialFolder` reads it on
 * cold start and `BrowseShellComponent` writes it from a `selectedSourceId`
 * effect. Both sides import this constant so the key can't silently drift.
 */
export const LAST_SOURCE_KEY = 'cm.lastSourceId';

@Injectable({ providedIn: 'root' })
export class LibraryServerFolders {
  private readonly store = inject(LibraryStore);
  private readonly status = inject(LibraryStatusService);
  private readonly selection = inject(LibrarySelection);
  private readonly api = inject(SERVER_LIBRARY_IO, { optional: true });
  private readonly prefs = inject(BrowsePreferencesService);
  private readonly tree = inject(LibraryServerTree);

  /**
   * Self-Hosted entry point: list folders from the API, populate the sidebar.
   *
   * Hosted variant should not call this — it uses `openFolder(handle)` via the
   * File System Access picker on the landing page.
   */
  loadFolderTree(): void {
    if (this.store.backend !== 'self-hosted') return;
    if (!this.api) return;

    this.status.backendLoading.set(true);
    this.status.backendError.set(null);
    this.status.backendEmpty.set(false);

    // Restricted member (#2893): no file browsing. Keep the folder metadata
    // (path resolution for timeline thumbs) but never build the sidebar tree
    // or land on a folder grid — timeline is the home surface.
    const canBrowse = this.api.canBrowseFiles?.() ?? true;
    this.api.listFolders().subscribe({
      next: (folders) => {
        this.store.registeredFolders.set(folders);
        // Restricted member (#2893): no file browsing. The folder metadata is
        // kept (path resolution for timeline thumbs) but the sidebar tree is
        // never built and timeline is the home surface — so the #2892
        // connectivity filtering below is moot for them.
        if (!canBrowse) {
          if (this.prefs.viewMode() === 'folder') this.prefs.setViewMode('timeline');
          this.status.backendLoading.set(false);
          return;
        }
        // Disconnected roots (unmounted share, unplugged drive) stay out of
        // the sidebar; Settings → Sources is where they surface (#2892).
        // `connected` is absent on pre-upgrade servers — treat as connected.
        const connected = folders.filter((f) => f.connected !== false);
        this._applyFolderTree(connected);
        if (folders.length === 0) {
          this.status.backendEmpty.set(true);
        } else if (connected.length === 0) {
          // Libraries exist but none are reachable. The inline "add a
          // folder" empty state would be misleading here — show a retryable
          // banner instead.
          this.status.backendError.set(
            'All library sources are currently unreachable. Check that your drives or network shares are mounted, then retry — or review them under Settings → Sources.',
          );
        } else {
          // Land the user on a folder so the grid isn't an empty "pick a
          // folder" state. Skipped when something already set the selection
          // (e.g. BrowseShell read `?folder=<absPath>` from the URL on cold
          // start, or the user clicked a folder mid-flight).
          this._selectInitialFolder(connected);
        }
        this.status.backendLoading.set(false);
      },
      error: (err: HttpErrorResponse) => {
        this.status.backendLoading.set(false);
        this.status.backendError.set(
          err.status >= 500
            ? `Server error (${err.status}). The Maple API may be down.`
            : `Failed to load folders: ${err.message}`,
        );
      },
    });
  }

  /**
   * Pick a folder to land on after a `loadFolderTree` returns:
   *   1. Respect any pre-set `selectedSourceId` (a deep link or reload on
   *      `/browse/<slug>/<relPath>` opened it in BrowseShell before the
   *      libraries were known). Its rows could not be revealed then, so
   *      reveal them now that the library roots exist.
   *   2. Otherwise, try the last source the user picked (localStorage).
   *      Either the registered library itself, or a sub-folder inside one.
   *   3. Otherwise, open the first registered library.
   */
  private _selectInitialFolder(folders: ApiFolder[]): void {
    const existing = this.selection.selectedSourceId();
    if (existing && existing.includes(':')) {
      // URL deep-link applied selection before libraries were known. The grid
      // already fetched it via openSelfHostedSubfolder; the tree could not
      // show its row then, so open the way down to it now.
      this.tree.revealFolder(existing);
      return;
    }

    const lastId = TypedStorage.getRaw(LAST_SOURCE_KEY);

    // New format: slug:relPath — restore directly.
    if (lastId && lastId.includes(':') && !lastId.startsWith('fs:')) {
      try {
        const addr = parseAddress(lastId);
        const owning = folders.find((f) => f.slug === addr.slug || f.id === addr.slug);
        if (owning) {
          this.openSelfHostedSubfolder(addr.relPath, lastId);
          return;
        }
      } catch {
        // Unparseable — fall through to first library.
      }
    }

    // Legacy `fs:<absPath>` in localStorage — hard-cutover: the fs: scheme is
    // gone; fall back to the first registered library as if nothing was stored.
    // (The user's folder history is discarded on first run after upgrade.)

    const first = folders[0];
    if (first) this.openSelfHostedFolder(first);
  }

  /**
   * Self-Hosted: register a new library folder, then refresh the tree.
   * Called by LibraryPickerComponent on the empty-state of BrowseShell.
   */
  addLibraryFolder(absPath: string): void {
    if (this.store.backend !== 'self-hosted') return;
    if (!this.api) return;

    this.status.backendLoading.set(true);
    this.status.backendError.set(null);

    this.api.registerFolder(absPath).subscribe({
      next: () => {
        this.store.closeLibraryPicker();
        this.loadFolderTree();
      },
      error: (err: HttpErrorResponse) => {
        this.status.backendLoading.set(false);
        const detail = err?.error?.error ?? err?.message ?? 'Unknown error';
        this.status.backendError.set(`Failed to register folder: ${detail}`);
      },
    });
  }

  /**
   * Self-Hosted: open a registered library by walking its filesystem.
   *
   * Builds a MapleAddress from the folder's slug (M1 field) and calls
   * `LibrarySource.listFolder` via `openSelfHostedSubfolder`. Falls back to
   * the `id`-derived root address when `slug` is absent (pre-M1 API response).
   */
  openSelfHostedFolder(folder: ApiFolder): void {
    if (this.store.backend !== 'self-hosted') return;

    const slug = folder.slug ?? folder.id;
    const rootAddr: MapleAddress = { slug, relPath: '' };
    const sourceId = formatAddress(rootAddr);
    this.openSelfHostedSubfolder('', sourceId);
  }

  /**
   * Self-Hosted: open an arbitrary directory inside a registered library.
   *
   * `relPath` is the POSIX-relative path within the library root (empty string
   * for the library root itself). `sourceId` is the full `slug:relPath`
   * MapleAddress string for this node — when omitted the store is checked for
   * a node whose address matches the relPath, otherwise the `slug:relPath`
   * form of any registered library slug + relPath is synthesised.
   */
  openSelfHostedSubfolder(relPath: string, sourceId?: string, selectAssetId?: AssetId): void {
    if (this.store.backend !== 'self-hosted') return;

    const id = sourceId ?? this.store.sourceIdForRelPath(relPath) ?? `unknown:${relPath}`;
    // Set the selection synchronously so the file-list breadcrumb + grid
    // empty-state reflect the click immediately, before the HTTP response.
    // Landing on a DIFFERENT folder drops the previous folder's asset/folder
    // selection and range anchors — nothing is selected in a freshly opened
    // folder unless the caller asked for a specific asset below (#2976
    // removed the old select-the-first-photo fallback).
    if (this.selection.selectedSourceId() !== id) {
      this.selection.resetForSourceChange();
    }
    this.selection.selectedSourceId.set(id);
    // Open the tree down to this folder so its row shows, as a click through
    // the tree would have; a deep link, a reload or a grid folder tile lands
    // here with no path of open rows to it.
    this.tree.revealFolder(id);
    this.status.backendLoading.set(true);
    this.status.backendError.set(null);
    this.status.backendEmpty.set(false);

    // Select the requested asset only on the first paint that actually has
    // the target — a cached paint should land the cursor instantly, and the
    // later network revalidation must not clobber a selection the user made
    // in between.
    let selected = false;
    const trySelect = (): void => {
      if (selected || !selectAssetId) return;
      const target = this.store.assets().find((a) => a.id === selectAssetId);
      if (target) {
        this.selection.selectAsset(target.id);
        selected = true;
      }
    };

    const addr = parseAddress(id);
    this.tree.swrListFolder(
      addr,
      (listing, fresh) => {
        this._applyFolderListing(id, listing);
        trySelect();
        this.status.backendLoading.set(false);
        if (fresh && listing.folders.length === 0 && listing.images.length === 0) {
          // Empty folder — clear any leftover error banner; the grid will
          // show its own "Folder is empty" state. Only act on the fresh
          // listing so a stale-empty cache entry can't flash the empty state.
          this.status.backendEmpty.set(false);
        }
      },
      (err: HttpErrorResponse) => {
        this.status.backendLoading.set(false);
        const detail = err?.error?.error ?? err?.message ?? 'Unknown error';
        this.status.backendError.set(
          err.status >= 500
            ? `Server error (${err.status}) loading folder.`
            : `Failed to load folder: ${detail}`,
        );
      },
    );
  }

  /**
   * Apply a `/api/fs/dir` listing to state:
   *  - Drop the current `assetAbsPaths` entries for the source.
   *  - Build new `Asset` records from `listing.images` and key them on path.
   *  - Replace the source's assets in the grid.
   *  - Build new `GridFolderItem` records from `listing.dirs` and replace the
   *    source's folder tiles in the grid.
   *  - Push `listing.dirs` into the sidebar tree as children of the matching
   *    node so the lazy-expand chevron has something to reveal.
   */
  /**
   * Apply a `LibrarySource.listFolder` result to state:
   *  - Drop the current asset/folder entries for the source.
   *  - Build new `Asset` records from `listing.images`, keyed by their address.
   *  - Build new `GridFolderItem` records from `listing.folders` and update the
   *    source's folder tiles.
   *  - Push `listing.folders` into the sidebar tree as children of the node so
   *    the lazy-expand chevron has something to reveal.
   */
  /** Re-pulls one folder's listing from the server without navigating to it:
   * after a move, a trash or a restore, so the grid and tree show what the
   * server did. `childrenOnly` refreshes only the tree's children, leaving
   * unsaved ratings and labels in the grid alone. */
  refreshFolderListing(sourceId: string, childrenOnly = false): void {
    if (this.store.backend !== 'self-hosted') return;
    if (!sourceId.includes(':')) return;
    try {
      this.tree.swrListFolder(
        parseAddress(sourceId),
        (listing, fresh) => {
          if (!fresh) return;
          if (childrenOnly) this.tree.attachFolderChildren(sourceId, listing.folders);
          else this._applyFolderListing(sourceId, listing);
        },
        () => undefined,
      );
    } catch {
      // An id that does not parse as an address has nothing to refresh.
    }
  }

  private _applyFolderListing(sourceId: string, listing: FolderListing): void {
    // Purge stale assets for this source so stale address-keyed ids don't
    // linger after a rename or deletion.
    const stale = this.store
      .assets()
      .filter((a) => a.folderId === sourceId)
      .map((a) => a.id);
    for (const id of stale) {
      this.store.assetAbsPaths.delete(id);
      this.store.apiAssetIds.delete(id);
    }

    const newAssets: Asset[] = listing.images.map((img) => selfHostedAssetFromImage(img, sourceId));

    this.store.assets.update((list) => {
      const others = list.filter((a) => a.folderId !== sourceId);
      const previous = list.filter((a) => a.folderId === sourceId);
      const previousById = new Map(previous.map((a) => [a.id, a]));
      const hydratedAssets = newAssets.map((asset) => {
        const prev = previousById.get(asset.id);
        const cullingPatch = this.store.cullingPatchFor(asset.id);
        return {
          ...asset,
          ...(prev?.keywords !== undefined ? { keywords: prev.keywords } : {}),
          ...cullingPatch,
          ...(prev?.edited ? { edited: true } : {}),
        };
      });
      const merged = mergePreservingRefs(previous, hydratedAssets, assetsEqualForRender);
      return [...others, ...merged];
    });

    const newFolders: GridFolderItem[] = listing.folders.map((d) => ({
      id: d.address,
      name: d.name,
      parentSourceId: sourceId,
    }));

    this.store.gridFolders.update((list) => {
      const others = list.filter((f) => f.parentSourceId !== sourceId);
      return [...others, ...newFolders];
    });

    this.tree.attachFolderChildren(sourceId, listing.folders);
  }

  /**
   * Cold-load hydration for `/edit/<slug>/<relPath>` deep-links on Self-Hosted.
   *
   * Synthesizes a single placeholder Asset entry from the address so the editor
   * can mount immediately. Accepts `slug:relPath` addresses only (the legacy
   * `fs:<absPath>` scheme is retired post-M2 cutover).
   *
   * Caller should follow up with `openSelfHostedSubfolder(parentRelPath,
   * folderId, id)` to populate the filmstrip with siblings.
   */
  // fallow-ignore-next-line complexity
  hydrateSelfHostedFsAsset(id: AssetId, patch?: Partial<Asset>): Asset | null {
    if (this.store.backend !== 'self-hosted') return null;

    // Only slug:relPath addresses are accepted post-M2 cutover.
    // The legacy fs:<absPath> scheme is retired; callers that previously
    // passed fs: ids should use the new slug:relPath form.
    if (!id.includes(':')) return null;

    const isFs = id.startsWith('fs:');
    const absPath = isFs ? id.slice(3) : patch?.absPath;
    if (isFs && absPath) {
      this.store.assetAbsPaths.set(id, absPath);
    }

    const addr = parseAddress(id);
    const relPath = addr.relPath;
    const slug = addr.slug;

    if (!relPath) return null;
    const lastSlash = relPath.lastIndexOf('/');
    const filename = lastSlash >= 0 ? relPath.slice(lastSlash + 1) : relPath;
    const parentRelPath = lastSlash >= 0 ? relPath.slice(0, lastSlash) : '';
    const folderId: AssetId = formatAddress({ slug, relPath: parentRelPath });

    // Strip identity-bearing fields from `patch`.
    const {
      id: _ignoreId,
      absPath: _ignoreAbsPath,
      folderId: _ignoreFolderId,
      ...safePatch
    } = patch ?? {};
    void _ignoreId;
    void _ignoreAbsPath;
    void _ignoreFolderId;

    const resolvedAbsPath = absPath ?? patch?.absPath;

    const baseAsset: Asset = {
      id,
      filename,
      folderId,
      ...(resolvedAbsPath ? { absPath: resolvedAbsPath } : {}),
      rating: 0,
      flag: 'unflagged',
      colorLabel: null,
      thumbnailGradient: '',
      aspectRatio: 3 / 2,
      ...safePatch,
    };

    this.store.assets.update((list) => {
      const idx = list.findIndex((a) => a.id === id);
      if (idx === -1) return [...list, baseAsset];
      // Already present (e.g. listed via _applyFolderListing) — merge in any
      // richer metadata from the patch without clobbering existing fields.
      const existing = list[idx]!;
      const merged: Asset = {
        ...existing,
        ...(resolvedAbsPath ? { absPath: resolvedAbsPath } : {}),
        ...safePatch,
      };
      const next = list.slice();
      next[idx] = merged;
      return next;
    });

    return baseAsset;
  }

  private _applyFolderTree(folders: ApiFolder[]): void {
    // Each registered library is a top-level entry in the sidebar tree —
    // no wrapping `Folders` section. The page header ("Library" + ＋) is
    // rendered by the folder-tree component and serves as the only label
    // above the libraries themselves. The chevron on each library drives
    // `expandFsFolder()` to reveal subfolders; row click opens the grid.
    //
    // Node ids are now `slug:` (the library root address, relPath='') rather
    // than `fs:<absPath>`. The slug comes from M1's `ApiFolder.slug`; falls
    // back to `folder.id` (hex ObjectId) when the server is pre-M1.
    for (const f of folders) {
      const slug = f.slug ?? f.id;
      const rootId = formatAddress({ slug, relPath: '' });
      const label = f.label || f.path.split('/').filter(Boolean).pop() || f.path;
      this.store.ensureFsFolder(rootId, label, f.path);
    }
  }
}
