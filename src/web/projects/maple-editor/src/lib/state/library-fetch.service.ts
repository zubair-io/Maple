import { primarySidecarFilename } from '../xmp/sidecar-binding';
// Library fetch — folder/asset enumeration, XMP I/O, index writes.
//
// Coordinates the store (data + id-maps), selection (cursor placement), and
// cache (file handles + LRU priming) to bring assets into view from any of
// the three backends (FS Access folder, Self-Hosted FS-walk, Self-Hosted
// database). Also owns the debounced sidecar write and the `.maple/index.json`
// debounced mirror.

import { Injectable, inject } from '@angular/core';
import { Asset, AssetId, ColorLabel, Flag } from '../models/asset';
import { AdjustmentModel, defaultAdjustmentModel } from '../models/adjustment-model';
import { FolderAccessService } from '../folder-access/folder-access.service';
import { formatAddress } from '../addressing/maple-address';
import { MapleCacheService } from '../maple-cache/maple-cache.service';
import { XmpParserService } from '../xmp/xmp-parser.service';
import { readSidecar, sidecarParseFailed } from '../xmp/xmp-dom-utils';
import { HostedSidecarErrors } from './hosted-sidecar-errors.service';
import { XmpStoreService } from '../xmp/xmp-store.service';
import { WorkflowVariantStoreService } from '../xmp/workflow-variant-store.service';
import { PRIMARY_VARIANT_ID } from '../generated/workflow.generated';
import { PassthroughBucket, XmpMetadata } from '../xmp/xmp.types';
import { SidecarMergeAdoptionService } from './sidecar-merge-adoption.service';
import { FolderEntry, MapleFolderHandle } from '../folder-access/folder-access.types';
import { IndexedAsset } from '../maple-cache/maple-cache.types';
import { mergePreservingRefs } from './merge-by-id';
import { LibraryStore } from './library-store.service';
import { LibrarySelection } from './library-selection.service';
import { LibraryCache } from './library-cache.service';
import { LibraryStatusService } from './library-status.service';
import { isSupportedRaw } from './raw-extensions';
import { LibrarySlugRegistry } from '../addressing/library-slug-registry';
import { SingleFileXmpService, assertValidSingleFileXmp } from '../xmp/single-file-xmp.service';
import { hostedFolderSlug } from './hosted-folder-slug';
import { HostedFolderFacts } from './hosted-folder-facts.service';
import { assetsEqualForRender } from './library-fetch.asset-mapping';
import { LibraryFolderIndex } from './library-folder-index.service';
import { LibraryServerFolders } from './library-server-folders.service';
import { LibraryServerTree } from './library-server-tree.service';
import { LibrarySidecarWrites } from './library-sidecar-writes.service';

// RAW-extension detection moved to the dependency-free `raw-extensions`
// module (so the raw-pipeline service can import it without an import cycle).
// Re-exported here to preserve the existing public surface.
export { SUPPORTED_RAW_EXTENSIONS } from './raw-extensions';
export { isSupportedRaw };
export { selfHostedAssetFromImage } from './library-fetch.asset-mapping';
export { LAST_SOURCE_KEY } from './library-server-folders.service';

@Injectable({ providedIn: 'root' })
export class LibraryFetch {
  private readonly sidecarErrors = inject(HostedSidecarErrors);
  private readonly store = inject(LibraryStore);
  private readonly status = inject(LibraryStatusService);
  private readonly selection = inject(LibrarySelection);
  private readonly cache_ = inject(LibraryCache);
  private readonly fs = inject(FolderAccessService);
  private readonly mapleCache = inject(MapleCacheService);
  private readonly xmpParser = inject(XmpParserService);
  private readonly xmpStore = inject(XmpStoreService);
  private readonly hostedVariants = inject(WorkflowVariantStoreService);
  private readonly mergeAdoption = inject(SidecarMergeAdoptionService);
  private readonly slugRegistry = inject(LibrarySlugRegistry);
  private readonly singleFileXmp = inject(SingleFileXmpService);
  private readonly serverFolders = inject(LibraryServerFolders);
  private readonly serverTree = inject(LibraryServerTree);
  private readonly sidecarWrites = inject(LibrarySidecarWrites);
  private readonly folderIndex = inject(LibraryFolderIndex);
  private readonly facts = inject(HostedFolderFacts);
  private readonly hostedFolderHandles = new Map<string, MapleFolderHandle>();
  private hostedFolderActivation: Promise<void> = Promise.resolve();

  constructor() {
    this.mergeAdoption.follow((id, xml, model) => this.rememberWorkflowRestore(id, xml, model));
  }

  // ── Folder open ────────────────────────────────────────────────────────────

  activateHostedFolder(folderId: string): boolean {
    const folder = this.hostedFolderHandles.get(folderId);
    if (!folder) return false;

    const activation = this.hostedFolderActivation.then(async () => {
      if (this.store.currentFolder() === folder) {
        this.selection.selectedSourceId.set(folderId);
      } else {
        await this.openFolder(folder, folderId);
      }
      this.status.backendError.set(null);
    });
    this.hostedFolderActivation = activation.catch((error: unknown) => {
      const detail = error instanceof Error ? error.message : String(error);
      this.status.backendError.set(`Failed to open folder: ${detail}`);
      console.error('LibraryFetch: hosted folder activation failed', error);
    });
    return true;
  }

  /**
   * Open a folder, load its assets, and integrate the .maple/ cache.
   *
   * Flow:
   * 1. Try .maple/index.json — if warm, populate culling from cache.
   * 2. Enumerate RAW files; build Asset records.
   * 3. For each RAW, try to read a .xmp sidecar (culling overrides cache).
   * 4. Populate assets signal + sidebarTree.
   * 5. Store FolderEntry handles for lazy byte reads.
   *
   * Complexity is pre-existing and out of scope for #2976 (which touched
   * only `openSelfHostedSubfolder` in this file) — the Hosted open flow
   * predates it unchanged; same inherited-finding reasoning as
   * browse-shell.component.ts's onKeydown suppression (PR #2293).
   */
  // fallow-ignore-next-line complexity
  async openFolder(folder: MapleFolderHandle, knownFolderId?: string): Promise<void> {
    // A re-open must observe the latest authored sidecars, including a debounce
    // that has not fired yet. Leave the old workspace active if publication fails.
    if (this.store.currentFolder()) await this.xmpStore.flushAll();
    // Detach the previous workspace before doing any asynchronous I/O. If the
    // new handle has lost permission (or enumeration otherwise fails), keeping
    // it current would let edits from the still-rendered previous view write a
    // same-named sidecar into the wrong directory.
    this.store.currentFolder.set(null);
    this.store.singleFileMemoryOnly.set(false);
    this.cache_.clearAll();

    // 1. Load .maple/index.json for cached culling state.
    const index = await this.mapleCache.readIndex(folder);
    this.store.folderIndex = index ?? this.mapleCache.emptyIndex();

    // 2. Enumerate folder entries.
    const entries = await this.fs.listEntries(folder);
    const rawEntries = entries.filter((e) => e.kind === 'file' && isSupportedRaw(e.name));

    // Build a lookup of culling from the index (cache, non-authoritative).
    const indexMap = new Map<string, IndexedAsset>(
      (index?.assets ?? []).map((a) => [a.filename, a]),
    );

    const folderSlug = await hostedFolderSlug(this.slugRegistry, folder);
    const newAssets: Asset[] = [];
    const folderId = knownFolderId ?? `f-${folderSlug}`;
    const newAdjustments = new Map<AssetId, AdjustmentModel>();
    const newPassthroughs = new Map<AssetId, PassthroughBucket>();
    const newMetadata = new Map<AssetId, XmpMetadata>();
    const newDocuments = new Map<string, string | null>();
    const sidecarLoadErrors = new Map<AssetId, string>();
    const childFolders = await this.hostedChildFolders(entries, folderId);
    const previousAssetIds = this.store
      .assets()
      .filter((asset) => asset.folderId === folderId)
      .map((asset) => asset.id);

    for (const entry of rawEntries) {
      const filename = entry.name;
      // A folder asset's id doubles as its stable local address. The preview
      // cache resolver parses this relPath to reach
      // `<dir>/.maple/previews/<filename>.avif`; UUIDs made every real folder
      // open cacheless even though its file handle was available.
      const id = formatAddress({ slug: folderSlug, relPath: filename });
      // A sidecar miss is authoritative on reopen: never carry an in-memory
      // adjustment forward merely because this stable id existed before.
      newAdjustments.set(id, defaultAdjustmentModel());

      // Register file handle for lazy reads.
      this.cache_.registerHandle(id, entry);

      // Start with culling from cache (non-authoritative).
      const cached = indexMap.get(filename);
      let rating: number = cached?.culling?.rating ?? 0;
      let flag: Flag = (cached?.culling?.flag ?? 'unflagged') as Flag;
      let colorLabel: ColorLabel = (cached?.culling?.colorLabel ?? null) as ColorLabel;
      // True iff we successfully read an XMP sidecar — the v0.1 signal
      // behind the S2 "Edited" filter chip (#628). Mirrors the Apple
      // side's `AssetRef.hasEdits` sidecar-existence predicate.
      let edited = false;
      let keywords: string[] = [];

      // XMP sidecar is authoritative — parse both culling + full AdjustmentModel.
      const xmpName = primarySidecarFilename(filename);
      const binding = this.xmpStore.bindingFor(id, folder, filename);
      newDocuments.set(binding.filename, null);
      try {
        // The selected workflow variant can outlive a folder switch. Read its
        // document instead of placing the primary model under its write binding.
        const xmpText =
          binding.variantId === PRIMARY_VARIANT_ID
            ? new TextDecoder('utf-8', { fatal: true }).decode(
                await this.fs.readFile(folder, xmpName),
              )
            : await this.hostedVariants.read(folder, xmpName, binding.variantId);
        if (xmpText === null) throw Error('Selected variant sidecar is missing.');
        newDocuments.set(binding.filename, xmpText);
        if (sidecarParseFailed(readSidecar(xmpText).document)) {
          throw new Error(`Malformed XMP sidecar: ${xmpName}`);
        }

        // Culling fields (P5) + IPTC keywords (#632).
        const culling = this.xmpParser.parseCulling(xmpText);
        rating = culling.rating;
        flag = culling.flag;
        colorLabel = culling.colorLabel;
        keywords = [...(culling.keywords ?? [])];

        // Full AdjustmentModel (P6).
        const { model, passthrough, metadata } = this.xmpParser.parseAdjustmentModel(xmpText);
        const fullModel: AdjustmentModel = { ...defaultAdjustmentModel(), ...model };
        newAdjustments.set(id, fullModel);
        newPassthroughs.set(id, passthrough);
        newMetadata.set(id, metadata);

        edited = true;
      } catch (error) {
        if (!(error instanceof DOMException && error.name === 'NotFoundError')) {
          // The index is a cache. A failed save can leave optimistic culling
          // there even though the authored sidecar was never changed.
          rating = 0;
          flag = 'unflagged';
          colorLabel = null;
          keywords = [];
          sidecarLoadErrors.set(
            id,
            `The XMP sidecar for ${filename} is unreadable. Maple is showing the original without edits. Repair the sidecar before editing.`,
          );
        }
        // A missing sidecar is normal. An unreadable one stays untouched and
        // is guarded from edits; neither can supply adjustment overrides.
      }

      const asset: Asset = {
        id,
        filename,
        folderId,
        rating,
        flag,
        colorLabel,
        keywords,
        thumbnailGradient: '',
        aspectRatio: 3 / 2, // corrected after first decode
        edited,
      };
      newAssets.push(asset);
    }

    this.store.assets.update((list) => {
      // Replace this folder's assets, and any record of the same directory opened by
      // another path (the picker vs its parent's tile), which shares their ids.
      const listed = new Set(newAssets.map((a) => a.id));
      const others = list.filter((a) => a.folderId !== folderId && !listed.has(a.id));
      const previous = list.filter((a) => a.folderId === folderId);
      const merged = mergePreservingRefs(
        previous,
        this.facts.recall(newAssets),
        assetsEqualForRender,
      );
      return [...others, ...merged];
    });

    // Replace, rather than merge, persistence-derived state for this folder.
    // Every current asset receives either its loaded model or defaults, while
    // files removed since the prior enumeration lose their orphaned state.
    this.store.adjustmentModels.update((map) => {
      const next = new Map(map);
      for (const id of previousAssetIds) next.delete(id);
      for (const [id, adjustment] of newAdjustments) {
        this.store.lensCorrections.invalidateProfileReplacement(id, map.get(id), adjustment);
        next.set(id, adjustment);
      }
      return next;
    });
    this.xmpStore.replacePassthroughs(
      new Set([...previousAssetIds, ...newAdjustments.keys()]),
      newPassthroughs,
      newMetadata,
    );
    this.xmpStore.replaceLoadedDocuments(folder, newDocuments);
    this.sidecarErrors.errors.set(sidecarLoadErrors);

    // The handle becomes the active persistence target only after its assets
    // and sidecars have finished loading. Until this point the previous view
    // can still be rendered, so attaching the new folder sooner could route a
    // last-second edit to the wrong directory.
    this.store.currentFolderId = folderId;
    this.store.currentFolder.set(folder);
    this.hostedFolderHandles.set(folderId, folder);
    for (const child of childFolders) this.hostedFolderHandles.set(child.id, child.handle);
    this.store.gridFolders.update((list) => [
      ...list.filter((f) => f.parentSourceId !== folderId),
      ...childFolders.map(({ id, name }) => ({ id, name, parentSourceId: folderId })),
    ]);

    // 3. Ensure the folder appears in the sidebar tree, with its sub-folders under it.
    this.store.ensureFolder(folderId, folder.name);
    this.serverTree.attachFolderChildren(
      folderId,
      childFolders.map(({ id, name }) => ({ name, address: id })),
    );
    // A different folder drops the stale focus a rating key would otherwise hit (#4683).
    if (this.selection.selectedSourceId() !== folderId) this.selection.resetForSourceChange();
    this.selection.selectedSourceId.set(folderId);

    void this.facts.load(
      folderId,
      rawEntries.map((entry) => ({
        id: formatAddress({ slug: folderSlug, relPath: entry.name }),
        entry,
      })),
      childFolders,
    );
  }

  /** A local folder's own sub-folders, each reachable by an id under its parent's. The
   * fallback backend (a flat file list) cannot open sub-folders, so it lists none. */
  private async hostedChildFolders(
    entries: readonly FolderEntry[],
    parentId: string,
  ): Promise<{ id: string; name: string; handle: MapleFolderHandle }[]> {
    const directories = entries.filter((e) => e.kind === 'directory' && !e.name.startsWith('.'));
    const opened = await Promise.all(
      directories.map((entry) =>
        entry.getSubFolder().then(
          (handle) => ({ id: `${parentId}/${entry.name}`, name: entry.name, handle }),
          () => null,
        ),
      ),
    );
    return opened.filter((child) => child !== null);
  }

  // ── Server-backed folders (see LibraryServerFolders) ───────────────────────

  loadFolderTree(): void {
    this.serverFolders.loadFolderTree();
  }

  addLibraryFolder(absPath: string): void {
    this.serverFolders.addLibraryFolder(absPath);
  }

  refreshFolderListing(sourceId: string, childrenOnly = false): void {
    this.serverFolders.refreshFolderListing(sourceId, childrenOnly);
  }

  openSelfHostedSubfolder(relPath: string, sourceId?: string, selectAssetId?: AssetId): void {
    this.serverFolders.openSelfHostedSubfolder(relPath, sourceId, selectAssetId);
  }

  expandFsFolder(node: {
    id: string;
    absPath?: string;
    childrenStatus?: 'loading' | 'loaded' | 'error';
  }): void {
    this.serverTree.expandFsFolder(node);
  }

  hydrateSelfHostedFsAsset(id: AssetId, patch?: Partial<Asset>): Asset | null {
    return this.serverFolders.hydrateSelfHostedFsAsset(id, patch);
  }

  // ── addImportedAsset (legacy path — drag-drop without FS Access folder) ────

  /**
   * Add a RAW file as a new Asset entry from raw bytes (in-memory import).
   * Bytes are kept in the LRU cache; older entries are evicted when over budget.
   *
   * Pass `explicitId` to reuse an id already persisted on disk; callers that
   * don't care get a fresh UUID.
   */
  addImportedAsset(bytes: Uint8Array, filename: string, explicitId?: AssetId): AssetId {
    const id = explicitId ?? crypto.randomUUID();
    // If an asset with this id already exists (hydration after reload), just
    // refresh the bytes — don't duplicate the sidebar entry or asset record.
    const existing = this.store.findAsset(id);
    if (!existing) {
      const asset: Asset = {
        id,
        filename,
        folderId: 'f-imported',
        rating: 0,
        flag: 'unflagged',
        colorLabel: null,
        thumbnailGradient: '',
        aspectRatio: 3 / 2,
      };
      this.store.assets.update((list) => [...list, asset]);
      void this.facts.loadImported(id, bytes);
    }
    // Populate both paths so bytesFor() and bytesForAsset() both work.
    this.cache_.primeBytes(id, bytes);
    this.store.ensureImportedFolder();
    return id;
  }

  /**
   * Enter Hosted's single-file workspace with exactly one imported asset.
   * Clears a previous folder handle before selection so sidecar scheduling can
   * never target an unrelated folder, and replaces prior standalone imports so
   * the editor cannot grow a filmstrip across separate single-file sessions.
   */
  enterSingleFileWorkspace(
    bytes: Uint8Array,
    filename: string,
    explicitId?: AssetId,
    memoryOnly = false,
    xmp?: string,
  ): AssetId {
    if (xmp !== undefined) assertValidSingleFileXmp(xmp);
    const importedIds = new Set(
      this.store
        .assets()
        .filter((asset) => asset.folderId === 'f-imported')
        .map((asset) => asset.id),
    );
    this.store.currentFolder.set(null);
    this.store.singleFileMemoryOnly.set(memoryOnly);
    this.store.folderIndex = null;
    this.store.assets.update((assets) => assets.filter((asset) => asset.folderId !== 'f-imported'));
    if (importedIds.size > 0) {
      for (const id of importedIds) this.cache_.evictImportedAsset(id);
      this.xmpStore.replacePassthroughs(importedIds, new Map());
      this.store.adjustmentModels.update((models) => {
        const next = new Map(models);
        for (const id of importedIds) next.delete(id);
        return next;
      });
    }

    const id = this.addImportedAsset(bytes, filename, explicitId);
    this.singleFileXmp.open(id, xmp);
    this.selection.selectedSourceId.set('f-imported');
    this.selection.selectAsset(id);
    return id;
  }

  // ── Sidecar writes (see LibrarySidecarWrites) ──────────────────────────────

  scheduleSidecarWrite(id: AssetId, adjustmentPatch?: Partial<AdjustmentModel>): void {
    this.sidecarWrites.scheduleSidecarWrite(id, adjustmentPatch);
  }

  settleSidecar(id: AssetId): Promise<void> {
    return this.sidecarWrites.settleSidecar(id);
  }

  rememberWorkflowRestore(id: AssetId, xml: string, model: AdjustmentModel): void {
    this.sidecarWrites.rememberWorkflowRestore(id, xml, model);
  }

  bindWorkflowVariant(
    id: AssetId,
    path: string,
    variantId: string,
    xml: string | null,
    model: AdjustmentModel,
  ): void {
    this.sidecarWrites.bindWorkflowVariant(id, path, variantId, xml, model);
  }

  flushPendingXmpWrites(): Promise<void> {
    return this.sidecarWrites.flushPendingXmpWrites();
  }

  // ── Folder index (see LibraryFolderIndex) ──────────────────────────────────

  flushPendingIndexWrites(): Promise<void> {
    return this.folderIndex.flushPendingIndexWrites();
  }

  updateIndexThumb(assetId: AssetId): Promise<void> {
    return this.folderIndex.updateIndexThumb(assetId);
  }
}
