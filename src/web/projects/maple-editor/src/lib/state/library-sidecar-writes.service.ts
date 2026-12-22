// Sidecar writes — the debounced XMP write for an edited asset, on a local folder or through a
// server, and the flushes that settle it. Split from LibraryFetch, which delegates here.

import { DestroyRef, Injectable, inject } from '@angular/core';
import { firstValueFrom } from 'rxjs';
import { LibrarySlugRegistry } from '../addressing/library-slug-registry';
import type { MapleFolderHandle } from '../folder-access/folder-access.types';
import { AdjustmentModel, defaultAdjustmentModel } from '../models/adjustment-model';
import type { Asset, AssetId } from '../models/asset';
import { SelfHostedWorkflowWriterService } from '../xmp/self-hosted-workflow-writer.service';
import { SidecarSaveStateService } from '../xmp/sidecar-save-state.service';
import { SidecarStore } from '../xmp/sidecar.store';
import { SingleFileXmpService } from '../xmp/single-file-xmp.service';
import { XmpAdjustmentRestoreService } from '../xmp/xmp-adjustment-restore.service';
import { XmpParserService } from '../xmp/xmp-parser.service';
import { XmpSerializerService } from '../xmp/xmp-serializer.service';
import { XmpStoreService } from '../xmp/xmp-store.service';
import type { XmpCulling } from '../xmp/xmp.types';
import { LibraryStore } from './library-store.service';

interface PendingApiSidecar {
  readonly path: string;
  readonly variantId: string;
  readonly model: AdjustmentModel;
  readonly patch: Partial<AdjustmentModel>;
  readonly culling: XmpCulling;
  readonly cullingPatch: Readonly<Partial<XmpCulling>>;
  readonly revision: number;
}

@Injectable({ providedIn: 'root' })
export class LibrarySidecarWrites {
  private readonly store = inject(LibraryStore);
  private readonly xmpParser = inject(XmpParserService);
  private readonly xmpStore = inject(XmpStoreService);
  private readonly xmpSerializer = inject(XmpSerializerService);
  private readonly sidecarStore = inject(SidecarStore);
  private readonly workflowWriter = inject(SelfHostedWorkflowWriterService);
  private readonly sidecarSave = inject(SidecarSaveStateService);
  private readonly xmpRestore = inject(XmpAdjustmentRestoreService);
  private readonly slugRegistry = inject(LibrarySlugRegistry);
  private readonly singleFileXmp = inject(SingleFileXmpService);

  // ── Self-Hosted XMP write debounce ────────────────────────────────────────
  private readonly API_XMP_DEBOUNCE_MS = 200;
  private readonly _apiXmpTimers = new Map<AssetId, ReturnType<typeof setTimeout>>();
  private readonly _apiXmpPending = new Map<AssetId, PendingApiSidecar>();
  private readonly _apiXmpInFlight = new Map<AssetId, Promise<void>>();
  /** User-authored adjustment fields layered over the persisted sidecar base. */
  private readonly _apiAdjustmentPatches = new Map<AssetId, Partial<AdjustmentModel>>();

  constructor() {
    inject(DestroyRef).onDestroy(() => {
      for (const timer of this._apiXmpTimers.values()) {
        clearTimeout(timer);
      }
      this._apiXmpTimers.clear();
    });
  }

  /**
   * Schedule a debounced XMP sidecar write for `id`.
   * Does nothing if there is no writable folder or asset.
   */
  scheduleSidecarWrite(id: AssetId, adjustmentPatch?: Partial<AdjustmentModel>): void {
    const asset = this.store.findAsset(id);
    if (!asset) return;

    // Any scheduled persistence (adjustments AND culling) marks the asset
    // session-edited, so a late sidecar restore (#2406) can't overwrite the
    // model this write is about to serialize.
    this.store.markSessionEdited(id);

    const fullModel = this.store.adjustmentModels().get(id) ?? defaultAdjustmentModel();
    const culling = this._cullingFor(asset);

    if (this.store.backend === 'self-hosted') {
      if (adjustmentPatch) {
        this._apiAdjustmentPatches.set(id, {
          ...this._apiAdjustmentPatches.get(id),
          ...adjustmentPatch,
        });
      }
      this._scheduleApiXmpWrite(id, culling, fullModel);
      return;
    }

    const folder = this.store.currentFolder();
    if (!folder?.write) {
      this.singleFileXmp.markEdited(id);
      return;
    }
    if (this._refuseForeignFolderWrite(id, asset, folder)) return;
    this.xmpStore.scheduleWrite(id, folder, asset.filename, fullModel, culling);
  }

  private _cullingFor(asset: Asset): XmpCulling {
    return {
      rating: asset.rating,
      flag: asset.flag,
      colorLabel: asset.colorLabel,
      // IPTC keywords (#632) — round-tripped through dc:subject. Empty
      // / undefined writes the same default-no-element sidecar.
      keywords: asset.keywords ?? [],
    };
  }

  /**
   * The sidecar name comes from the asset but the directory from the open
   * folder, so an asset another folder owns would overwrite that folder's
   * same-basename sidecar with a foreign model (#4683). Reports the refusal
   * through the save state and returns true when the write must not happen.
   */
  private _refuseForeignFolderWrite(id: AssetId, asset: Asset, folder: MapleFolderHandle): boolean {
    const folderSlug = this.slugRegistry.slugFor(folder);
    if (folderSlug && `f-${folderSlug}` === asset.folderId) return false;
    const openFolderId = folder === this.store.currentFolder() ? this.store.currentFolderId : null;
    if (openFolderId === asset.folderId) return false;
    const revision = this.sidecarSave.queued(id);
    this.sidecarSave.failed(
      id,
      revision,
      new Error(`Sidecar for ${asset.filename} belongs to ${asset.folderId}, not the open folder`),
    );
    return true;
  }

  private _scheduleApiXmpWrite(id: AssetId, culling: XmpCulling, model: AdjustmentModel): void {
    // Gate on a resolvable source path — no path, no XMP target. `absPathFor`
    // resolves post-M2 `slug:relPath` addresses through the registered
    // library roots; the raw `assetAbsPaths` map only ever held legacy
    // FS-walk ids and is empty post-cutover (#2406).
    const absPath = this.store.absPathFor(id);
    if (!absPath) {
      const revision = this.sidecarSave.queued(id);
      this.sidecarSave.failed(id, revision, new Error(`No writable sidecar path for ${id}`));
      return;
    }

    const revision = this.sidecarSave.queued(id);
    const variantId = this.store.workflowVariants.variantFor(id, absPath);
    this._apiXmpPending.set(id, {
      path: absPath,
      variantId,
      model,
      patch: this._apiAdjustmentPatches.get(id) ?? {},
      culling,
      cullingPatch: this.store.cullingPatchFor(id),
      revision,
    });
    this.workflowWriter.noteModel(absPath, model, variantId);

    const existing = this._apiXmpTimers.get(id);
    if (existing) clearTimeout(existing);

    const timeout = setTimeout(() => {
      this._apiXmpTimers.delete(id);
      void this._flushApiXmpWrite(id).catch(() => undefined);
    }, this.API_XMP_DEBOUNCE_MS);
    this._apiXmpTimers.set(id, timeout);
  }

  private _flushApiXmpWrite(id: AssetId): Promise<void> {
    const pending = this._apiXmpPending.get(id);
    if (!pending) return Promise.resolve();
    const absPath = pending.path;
    this._apiXmpPending.delete(id);

    // Re-use the canonical serializer so Self-Hosted XMP matches Hosted
    // byte-for-byte. Pull the passthrough bucket cached on load so unknown-
    // namespace attributes (Lightroom-specific tags, vendor extensions,
    // custom workflow metadata, etc.) survive a Maple edit cycle — matching
    // the Hosted path's round-trip guarantees.
    // Route through SidecarStore so the in-memory + IDB caches reflect the
    // optimistic write and roll back coherently on a failed POST. The store's
    // `write()` returns a Promise that rejects on network failure; we log
    // here and let consumers (e.g. an upcoming toast surface) decide what to
    // do with the error.
    // Serialize writes per asset. A second commit can be queued while the
    // previous request is still in flight; allowing both requests to race
    // could leave the older XML on disk if it completes last.
    const prior = this._apiXmpInFlight.get(id) ?? Promise.resolve();
    const write = prior
      .catch(() => undefined)
      .then(async () => {
        this.sidecarSave.saving(id, pending.revision);
        const xml = await this.serializeCapturedSidecar(id, pending);
        return this.sidecarStore.write(absPath, xml, pending.variantId);
      })
      .then(() => this.sidecarSave.saved(id, pending.revision))
      .catch((err) => {
        this.sidecarSave.failed(id, pending.revision, err);
        if (!this._apiXmpPending.has(id)) this._apiXmpPending.set(id, pending);
        console.error(`putXmp failed for asset ${id} (path=${absPath}):`, err);
        throw err;
      })
      .finally(() => {
        if (this._apiXmpInFlight.get(id) === write) this._apiXmpInFlight.delete(id);
      });
    this._apiXmpInFlight.set(id, write);
    return write;
  }

  private async serializeCapturedSidecar(id: AssetId, pending: PendingApiSidecar): Promise<string> {
    const currentSource =
      this.store.absPathFor(id) === pending.path &&
      this.store.workflowVariants.variantFor(id, pending.path) === pending.variantId;
    const persisted = currentSource
      ? await this.xmpRestore.loadForWrite(id)
      : await this.readCapturedSidecar(pending.path, pending.variantId);
    const model = this.store.hydrateAdjustment(id, {
      ...pending.model,
      ...persisted?.model,
      ...pending.patch,
    });
    this.hydrateActiveSidecar(id, pending, persisted);
    const culling = { ...pending.culling, ...persisted?.culling, ...pending.cullingPatch };
    const passthrough = persisted?.passthrough ?? this.xmpStore.passthroughFor(id);
    return this.xmpSerializer.serialize(
      model,
      passthrough,
      culling,
      passthrough ? undefined : this.xmpStore.metadataFor(id),
    );
  }

  private hydrateActiveSidecar(
    id: AssetId,
    pending: PendingApiSidecar,
    persisted: Awaited<ReturnType<XmpAdjustmentRestoreService['loadForWrite']>>,
  ): void {
    // The active view uses all current intent; a queued publication stays frozen.
    if (
      this.store.absPathFor(id) !== pending.path ||
      this.store.workflowVariants.variantFor(id, pending.path) !== pending.variantId
    )
      return;
    this.store.mergePersistedAdjustment(
      id,
      persisted?.model ?? {},
      this._apiAdjustmentPatches.get(id) ?? {},
    );
    this.store.mergePersistedCulling(id, persisted?.culling ?? pending.culling);
  }

  private async readCapturedSidecar(path: string, variantId: string) {
    const xml = await firstValueFrom(this.workflowWriter.read(path, variantId));
    return xml === null
      ? null
      : {
          ...this.xmpParser.parseAdjustmentModel(xml),
          culling: this.xmpParser.parseCulling(xml),
        };
  }

  /** Await only the selected asset, retaining per-asset batch failures. */
  async settleSidecar(id: AssetId): Promise<void> {
    const path = this.store.absPathFor(id);
    if (
      this._apiXmpPending.has(id) ||
      this._apiXmpInFlight.has(id) ||
      (path &&
        this.sidecarStore.hasPendingSemantic(
          path,
          this.store.workflowVariants.variantFor(id, path),
        ))
    )
      await this.flushSidecarWrite(id);
  }

  rememberWorkflowRestore(id: AssetId, xml: string, model: AdjustmentModel): void {
    this._apiAdjustmentPatches.set(id, structuredClone(model));
    this.xmpRestore.rememberConfirmed(id, xml);
  }

  /** Selection changes only after the old publication queue has settled (#4063). */
  bindWorkflowVariant(
    id: AssetId,
    path: string,
    variantId: string,
    xml: string | null,
    model: AdjustmentModel,
  ): void {
    if (this.store.absPathFor(id) !== path)
      throw Error('The source changed while selecting a variant.');
    this.store.workflowVariants.bind(id, path, variantId);
    this._apiAdjustmentPatches.set(id, structuredClone(model));
    if (xml === null) this.xmpRestore.invalidateForAsset(id);
    else this.xmpRestore.rememberConfirmed(id, xml);
  }

  /** Await only the selected asset, retaining per-asset batch failures. */
  flushSidecarWrite(id: AssetId): Promise<void> {
    if (this.store.backend !== 'self-hosted') return this.xmpStore.flushAsset(id);
    const timer = this._apiXmpTimers.get(id);
    if (timer) clearTimeout(timer);
    this._apiXmpTimers.delete(id);
    if (this._apiXmpPending.has(id)) return this._flushApiXmpWrite(id);
    const inFlight = this._apiXmpInFlight.get(id);
    const path = this.store.absPathFor(id);
    const variantId = path ? this.store.workflowVariants.variantFor(id, path) : undefined;
    if (path && this.sidecarStore.hasPendingSemantic(path, variantId))
      return this.sidecarStore.retrySemantic(path, variantId);
    return inFlight ?? Promise.reject(new Error('No writable sidecar path for this photo.'));
  }

  /**
   * Flush all pending sidecar writes immediately (call from beforeunload).
   * Covers both Hosted (FS Access) and Self-Hosted (Bun API) paths.
   */
  async flushPendingXmpWrites(): Promise<void> {
    if (this.store.backend === 'self-hosted') {
      for (const timeout of this._apiXmpTimers.values()) clearTimeout(timeout);
      this._apiXmpTimers.clear();
      await Promise.all([...this._apiXmpPending.keys()].map((id) => this._flushApiXmpWrite(id)));
      await Promise.all(this._apiXmpInFlight.values());
      await this.sidecarStore.flushSemantic();
      return;
    }
    return this.xmpStore.flushAll();
  }
}
