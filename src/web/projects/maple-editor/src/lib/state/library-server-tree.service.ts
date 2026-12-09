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
import {
  formatAddress,
  parentAddress,
  parseAddress,
  type MapleAddress,
} from '../addressing/maple-address';
import { findSidebarEntry, type SidebarEntry } from '../models/folder';
import { BrowsePreferencesService } from './browse-preferences.service';
import { FOLDER_TREE_EXTENSIONS } from '../components/folder-tree/folder-tree-extension';
import { FOLDER_LISTING_CACHE } from './folder-listing-cache';
import { LibraryStore } from './library-store.service';

type ExpandableNode = {
  id: string;
  absPath?: string;
  childrenStatus?: 'loading' | 'loaded' | 'error';
};

/** When a folder's child rows are attached; see `LibraryServerTree.loadChildren`. */
type ChildLoad = { readonly first: Promise<void>; readonly settled: Promise<void> };

const SETTLED_LOAD: ChildLoad = { first: Promise.resolve(), settled: Promise.resolve() };

/** The addresses from the library root down to the folder above `address`,
 * root first: `lib:2026/Trip` gives `lib:` and `lib:2026`. */
function ancestorAddresses(address: string): string[] {
  const chain: string[] = [];
  let parent = parentAddress(parseAddress(address));
  while (parent) {
    chain.unshift(formatAddress(parent));
    parent = parentAddress(parent);
  }
  return chain;
}

@Injectable({ providedIn: 'root' })
export class LibraryServerTree {
  private readonly store = inject(LibraryStore);
  private readonly librarySource: LibrarySource = inject(LIBRARY_SOURCE);
  private readonly folderCache = inject(FOLDER_LISTING_CACHE);
  private readonly prefs = inject(BrowsePreferencesService);
  private readonly expandSelectedRoot =
    inject(FOLDER_TREE_EXTENSIONS)?.expandSelectedLibraryRoot !== false;
  /** Child listings in flight, so a second caller waits on the same one. */
  private readonly childLoads = new Map<string, ChildLoad>();
  /** Network reads of a folder in flight, from any caller (the grid or the
   * tree), settled once the listing is applied or the read fails. */
  private readonly networkReads = new Map<string, Promise<void>>();
  /** Bumped by every `revealFolder`, so a newer selection stops an older walk. */
  private revealGeneration = 0;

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

    const read = this.librarySource.listFolder(addr).then(
      (listing) => {
        freshArrived = true;
        this.folderCache.put(cacheKey, listing);
        apply(listing, true);
      },
      (err: unknown) => {
        onError(err as HttpErrorResponse);
      },
    );
    this.networkReads.set(cacheKey, read);
    void read.finally(() => {
      if (this.networkReads.get(cacheKey) === read) this.networkReads.delete(cacheKey);
    });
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
   * Lazy-expand: load the children of a sub-folder node via its address (the
   * node's `id` is a `slug:relPath` MapleAddress string). No-ops if the node
   * is already loaded or in flight; flips status to `error` on failure, with
   * retry on the next call.
   *
   * `absPath` on legacy sidebar nodes is ignored — the address is the canonical
   * identifier after M2. Pass the node's `id` as the address.
   */
  expandFsFolder(node: ExpandableNode): void {
    this.loadChildren(node);
  }

  /** `expandFsFolder`, telling the caller when the children are attached:
   * `first` once any listing is (the cached one paints first), `settled` once
   * the network listing is or the read failed. A node already in flight hands
   * back the load already running. */
  private loadChildren(node: ExpandableNode): ChildLoad {
    // A cached listing marks the node loaded while its network listing is
    // still on the way; hand that load back so a caller can wait for it.
    const running = this.childLoads.get(node.id);
    if (running) return running;
    if (node.childrenStatus === 'loaded' || node.childrenStatus === 'loading') return SETTLED_LOAD;
    // node.id is the slug:relPath address after M2; skip if not parseable.
    if (!node.id.includes(':')) return SETTLED_LOAD;

    let addr: MapleAddress;
    try {
      addr = parseAddress(node.id);
    } catch {
      return SETTLED_LOAD;
    }

    // Mark in-flight so the chevron shows a spinner instead of refetching.
    this.store.sidebarTree.update((tree) =>
      this.store.patchTree(tree, node.id, (n) => ({ ...n, childrenStatus: 'loading' })),
    );

    let firstDone!: () => void;
    let settledDone!: () => void;
    const load: ChildLoad = {
      first: new Promise<void>((resolve) => (firstDone = resolve)),
      settled: new Promise<void>((resolve) => (settledDone = resolve)),
    };
    this.childLoads.set(node.id, load);
    const finish = (): void => {
      firstDone();
      settledDone();
      if (this.childLoads.get(node.id) === load) this.childLoads.delete(node.id);
    };
    this.swrListFolder(
      addr,
      (listing, fresh) => {
        this.attachFolderChildren(node.id, listing.folders);
        if (fresh) finish();
        else firstDone();
      },
      (err: HttpErrorResponse) => {
        const detail = err?.error?.error ?? err?.message ?? 'Unknown error';
        this.store.sidebarTree.update((tree) =>
          this.store.patchTree(tree, node.id, (n) => ({
            ...n,
            childrenStatus: 'error' as const,
            childrenError: detail,
          })),
        );
        finish();
      },
    );
    return load;
  }

  /**
   * Show the folder at `address` in the tree as if the person had clicked
   * down to it: open the library root and every folder above it, loading each
   * one's children so the next row down exists, then open the folder itself.
   * A deep link or a reload lands on a folder whose row the tree has not
   * loaded yet; without this the tree shows only the closed library root.
   *
   * Stops quietly where a row is missing: before the library list has loaded
   * (`LibraryServerFolders` calls this again once it has), or when a folder on
   * the way no longer exists. A newer call stops an older one.
   */
  revealFolder(address: string): void {
    const generation = ++this.revealGeneration;
    if (!address.includes(':')) return;
    let ancestors: string[];
    try {
      ancestors = ancestorAddresses(address);
    } catch {
      return;
    }
    void this.revealChain([...ancestors, address], generation);
  }

  private async revealChain(chain: readonly string[], generation: number): Promise<void> {
    const target = chain[chain.length - 1];
    let parentLoad: ChildLoad = SETTLED_LOAD;
    let parentId: string | null = null;
    for (const id of chain) {
      const node = await this.rowOnceListed(id, parentId, parentLoad);
      if (!node || generation !== this.revealGeneration) return;
      // A root row is already visible. Hosts can retain its chosen fold while
      // deep links still unfold every ancestor needed to reach a nested row.
      if ((chain.length > 1 || this.expandSelectedRoot) && this.prefs.folderOpen()[id] !== true) {
        this.prefs.setFolderOpen(id, true);
      }
      if (id === target) {
        this.attachCachedChildren(node);
        return;
      }
      parentLoad = this.loadChildren(node);
      parentId = id;
      await parentLoad.first;
      if (generation !== this.revealGeneration) return;
    }
  }

  /** The row for `id`, waiting when it is missing for its parent's listing to
   * settle: a cached listing of the parent may predate this folder, and the
   * network one has the final say, whoever asked for it (the tree's own load,
   * or the grid opening the parent). */
  private async rowOnceListed(
    id: string,
    parentId: string | null,
    parentLoad: ChildLoad,
  ): Promise<SidebarEntry | null> {
    const node = findSidebarEntry(this.store.sidebarTree(), id);
    if (node) return node;
    await parentLoad.settled;
    const pending = parentId ? this.networkReads.get(parentId) : undefined;
    if (pending) await pending.catch(() => undefined);
    return findSidebarEntry(this.store.sidebarTree(), id);
  }

  /** The selected folder's own listing is read by whoever opened it into the
   * grid, which attaches its children itself, unless that listing landed
   * before the row existed. Attach the copy it left in the memory cache
   * rather than reading the folder a second time. */
  private attachCachedChildren(node: SidebarEntry): void {
    if (node.childrenStatus === 'loaded') return;
    const cached = this.folderCache.peek(node.id);
    if (cached) this.attachFolderChildren(node.id, cached.folders);
  }
}
