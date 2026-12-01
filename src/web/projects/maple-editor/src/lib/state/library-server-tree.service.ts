// Server folder tree — the cached directory read and the sidebar nodes it fills, split from
// LibraryFetch so each file holds one responsibility.

import type { HttpErrorResponse } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { naturalCompare } from '@maple-ui/util';
import {
  LIBRARY_SOURCE,
  type FolderListing,
  type LibrarySource,
} from '../addressing/library-source';
import { formatAddress, parseAddress, type MapleAddress } from '../addressing/maple-address';
import type { SidebarEntry } from '../models/folder';
import { FOLDER_LISTING_CACHE } from './folder-listing-cache';
import { LibraryStore } from './library-store.service';

@Injectable({ providedIn: 'root' })
export class LibraryServerTree {
  private readonly store = inject(LibraryStore);
  private readonly librarySource: LibrarySource = inject(LIBRARY_SOURCE);
  private readonly folderCache = inject(FOLDER_LISTING_CACHE);

  /**
   * Stale-while-revalidate directory read. Paints the cached listing (from
   * the synchronous in-memory tier, else the async IndexedDB tier) so the
   * sidebar tree + grid appear instantly on re-navigation and full app
   * reloads, then always revalidates over the network and re-applies the
   * fresh listing on top.
   *
   * `apply` runs at most twice: once with the cached listing (`fresh=false`)
   * and once with the network listing (`fresh=true`). The network result is
   * authoritative and always wins — a late-arriving cache read is dropped
   * once the fresh listing has landed.
   */
  /**
   * Stale-while-revalidate directory read via LibrarySource.
   * Paints the cached FolderListing (in-memory, then IndexedDB) immediately,
   * then always revalidates over the network and re-applies on top.
   *
   * `apply` runs at most twice: once with `fresh=false` (cached) and once with
   * `fresh=true` (network). Network is authoritative; a late-arriving cached
   * read is dropped once the fresh listing has landed.
   */
  swrListFolder(
    addr: MapleAddress,
    apply: (listing: FolderListing, fresh: boolean) => void,
    onError: (err: HttpErrorResponse) => void,
  ): void {
    let freshArrived = false;
    const cacheKey = formatAddress(addr);

    const cached = this.folderCache.peek(cacheKey);
    if (cached) {
      apply(cached, false);
    } else {
      // No synchronous hit — try the persistent tier. Drop if network wins.
      void this.folderCache.get(cacheKey).then((listing) => {
        if (listing && !freshArrived) apply(listing, false);
      });
    }

    void this.librarySource.listFolder(addr).then(
      (listing) => {
        freshArrived = true;
        this.folderCache.put(cacheKey, listing);
        apply(listing, true);
      },
      (err: unknown) => {
        onError(err as HttpErrorResponse);
      },
    );
  }

  /**
   * Replace the children of the sidebar node identified by `sourceId` with
   * folder entries derived from a `FolderListing`. Marks the node as `loaded`.
   *
   * Preserves existing child entries (carrying over `childrenStatus`, `children`,
   * etc.) so a refetch of a parent doesn't wipe a deeper expanded subtree.
   */
  attachFolderChildren(sourceId: string, folders: { name: string; address: string }[]): void {
    this.store.sidebarTree.update((tree) =>
      this.store.patchTree(tree, sourceId, (n) => {
        const existingById = new Map<string, SidebarEntry>(
          (n.children ?? []).map((c) => [c.id, c]),
        );
        return {
          ...n,
          childrenStatus: 'loaded' as const,
          childrenError: undefined,
          // Alphabetical by display label (mirrors the grid folder sort in
          // library-selection.service) so the sidebar tree is stable rather
          // than following backend/filesystem listing order.
          children: folders
            .map((d) => {
              const prior = existingById.get(d.address);
              if (prior) return { ...prior, label: d.name };
              return {
                kind: 'folder' as const,
                id: d.address,
                label: d.name,
                count: null,
                // childrenStatus left undefined — fetched on first chevron expand.
              };
            })
            .sort((a, b) => naturalCompare(a.label, b.label)),
        };
      }),
    );
  }

  /**
   * Lazy-expand: load the children of a sub-folder node by absolute path.
   * Used by the folder-tree chevron click. No-ops if the node is already
   * loaded or in flight; flips status to `error` on failure with retry.
   */
  /**
   * Lazy-expand: load the children of a sub-folder node via its address (the
   * node's `id` is a `slug:relPath` MapleAddress string). No-ops if the node
   * is already loaded or in flight; flips status to `error` on failure.
   *
   * `absPath` on legacy sidebar nodes is ignored — the address is the canonical
   * identifier after M2. Pass the node's `id` as the address.
   */
  expandFsFolder(node: {
    id: string;
    absPath?: string;
    childrenStatus?: 'loading' | 'loaded' | 'error';
  }): void {
    if (node.childrenStatus === 'loading' || node.childrenStatus === 'loaded') return;
    // node.id is the slug:relPath address after M2; skip if not parseable.
    if (!node.id.includes(':')) return;

    // Mark in-flight so the chevron shows a spinner instead of refetching.
    this.store.sidebarTree.update((tree) =>
      this.store.patchTree(tree, node.id, (n) => ({ ...n, childrenStatus: 'loading' })),
    );

    try {
      const addr = parseAddress(node.id);
      this.swrListFolder(
        addr,
        (listing) => this.attachFolderChildren(node.id, listing.folders),
        (err: HttpErrorResponse) => {
          const detail = err?.error?.error ?? err?.message ?? 'Unknown error';
          this.store.sidebarTree.update((tree) =>
            this.store.patchTree(tree, node.id, (n) => ({
              ...n,
              childrenStatus: 'error' as const,
              childrenError: detail,
            })),
          );
        },
      );
    } catch {
      // Unparseable id — revert to undefined so the chevron can retry.
      this.store.sidebarTree.update((tree) =>
        this.store.patchTree(tree, node.id, (n) => ({ ...n, childrenStatus: undefined })),
      );
    }
  }
}
