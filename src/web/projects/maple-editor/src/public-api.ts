/*
 * Public API Surface of maple-editor
 */

export * from './lib/models/asset';
export * from './lib/models/color-label';
export * from './lib/models/folder';
export * from './lib/models/adjustment-model';
export * from './lib/state/library-state.service';
export * from './lib/diagnostics/ui-stall-log.service';
export * from './lib/state/library-status.service';
export * from './lib/state/browse-preferences.service';
export * from './lib/raw-pipeline/raw-pipeline.service';
export * from './lib/raw-pipeline/raw-pipeline.types';
export * from './lib/raw-pipeline/gpu-live-render.token';
export * from './lib/raw-pipeline/gpu-live-render.gate';
export * from './lib/raw-pipeline/canvas-color-space.pref';
export * from './lib/raw-pipeline/image-utils';
export * from './lib/raw-pipeline/embedded-preview.service';
export * from './lib/raw-pipeline/embedded-preview.types';

// T10 note: `raw-wasm-init.ts` is intentionally NOT re-exported from the
// library entry point. It imports directly from `./pkg/raw_wasm` (wasm-pack
// output) which is only resolvable by Angular's application builder (via the
// worker bundle), not ng-packagr. The bootstrapper is consumed exclusively
// by `raw-pipeline.worker.ts` through a relative import.

// T4: Hosted vs Self-Hosted backend selection
export * from './lib/workspace/library-backend.token';
export * from './lib/workspace/workspace-capabilities';
export * from './lib/workspace/workspace-persistence';
export * from './lib/workspace/server-library-io';
export * from './lib/workspace/hosted-workspace.providers';
export * from './lib/workspace/api-base-url.token';
export * from './lib/addressing/library-source';
export * from './lib/addressing/address-for-abs-path';

// #943 — Edited-image export (render + encode + download, sidecar refreshed)
export * from './lib/export/image-export.service';
export * from './lib/export/export-dialog.component';
export * from './lib/export/export-dialog.vm';
export * from './lib/export/download-blob';

// #713 — Observability (SigNoz / OpenTelemetry). Config model + IndexedDB
// cache + the SDK-wiring service + the global Angular error handler.

// LAN address discovery — settings CRUD model + the public report shape +
// the "switch to local network" banner (a redirect-with-handoff-code flow;
// see auth.service.ts's issueLanHandoffCode/redeemLanHandoff — WebAuthn
// requires a secure context a plain-HTTP LAN address can't provide, so the
// LAN origin gets its own session via a one-time code instead of silently
// swapping the API base URL underneath the page).

// P5: File System Access API + .maple/ cache protocol
export * from './lib/folder-access/folder-access.types';
export * from './lib/folder-access/folder-access.error';
export * from './lib/folder-access/folder-access.service';
export * from './lib/folder-access/drop-snapshot';
export * from './lib/folder-access/file-cache';
export * from './lib/maple-cache/maple-cache.types';
export * from './lib/maple-cache/maple-cache.service';
export * from './lib/maple-cache/sha';
export * from './lib/xmp/xmp.types';
export * from './lib/xmp/xmp-parser.service';

// P6: Full AdjustmentModel XMP read/write + debounced sidecar writes
export * from './lib/xmp/xmp-fields';
export * from './lib/xmp/xmp-serializer.service';
export * from './lib/xmp/xmp-store.service';

// #193 slice 1: canonical Store<T> shape + SidecarStore proof.
export * from './lib/xmp/sidecar-idb-cache';
export * from './lib/xmp/sidecar.store';
export * from './lib/xmp/sidecar-save-state.service';
export * from './lib/xmp/single-file-xmp.service';
export * from './lib/export/single-file-save-notice.vm';
// People page SWR cache (list + per-person detail).

// P7: Unified SPA shells + all components (moved from browse + editor apps)
export * from './lib/shells/browse-shell/browse-shell.component';
export * from './lib/shells/editor-shell/editor-shell.component';
export * from './lib/shells/rail-editor-shell/rail-editor-shell.component';
// Web Preview Surface Task 3 — fast static-image preview (no canvas/WASM).
export * from './lib/shells/preview-shell/preview-shell.component';
export * from './lib/shells/preview-shell/preview-video-access';

// Web responsive foundation (#2279) — the phone-tab shell fork is retired;
// RootShellComponent always renders the pane router-outlet (see its header
// comment).
export * from './lib/shells/protocol-handler.component';

// Service-worker app-update flow (background install + in-app toast + hard-nav
// on next route change). `toasts` bound into <mui-toast-container> by
// RootShellComponent / HostedRootShellComponent; init() wired from each
// app's bootstrap.
export * from './lib/sw/app-update.service';
// GPU live-render fallback notice (#2415). `toasts` bound into
// <mui-toast-container> the same way as AppUpdateService above.
export * from './lib/components/gpu-fallback-notice/gpu-fallback-notice.service';

// S1b (#598): phone-tier source picker drawer.
export * from './lib/shells/source-picker-drawer/source-picker-drawer.component';

// S6 (#621) — Info content (rating + flags + histogram + camera/location + keywords).
// Lean Info renderer for the phone bottom-sheet + tablet/desktop inspector slots.
// Self Hosted adds enrichment through the optional application composition
// slot; Hosted's dependency graph contains only the shared local sections.
// Maple UI migration (#3030, MW3): rating/flags, histogram, camera/location,
// and keywords now render through mui-ui molecules — see `info-panel.vm.ts`
// — so their retired bespoke components are no longer exported here.
export * from './lib/info/info-panel.component';
export * from './lib/info/info-panel.vm';
export * from './lib/info/info-panel-extension';
export * from './lib/info/info-filename-row.component';

// S5 (#625) — Editor shell was retired once the canvas-first editor reached
// feature parity (epic #1807); the shared drag bar / tool model / sub-param
// machinery below lives on, now consumed only by the canvas-first editor
// (`EditorShellComponent`, `shells/editor-shell/`).
export * from './lib/editor/tool-model';
export * from './lib/editor/tool-sub-param';
export * from './lib/editor/editor-state.service';
export * from './lib/editor/drag-bar.component';
export * from './lib/editor/value-chip.component';
export * from './lib/editor/sub-param-row.component';

// Presets (#1115, spec §10.7) — sparse-model storage + apply/save UI.
export * from './lib/editor/presets/preset-model';
export * from './lib/editor/presets/builtin-presets';
export * from './lib/editor/presets/user-preset-store';
export * from './lib/editor/presets/presets.service';
export * from './lib/editor/presets/presets-panel.component';

// Copy / paste / sync develop settings across multiple images (#944).
export * from './lib/editor/copy-paste/adjustment-groups';
export * from './lib/editor/copy-paste/adjustment-clipboard.service';
export * from './lib/editor/copy-paste/paste-settings-dialog.component';
export * from './lib/components/folder-tree/folder-tree.component';
export * from './lib/components/folder-tree/folder-tree-node.component';
export * from './lib/components/folder-tree/folder-tree-legacy-section.component';
export * from './lib/components/folder-tree/folder-tree-smart-row.component';
export * from './lib/components/folder-tree/folder-tree-library-root.component';
export * from './lib/components/folder-tree/folder-tree-footer.component';
export * from './lib/components/folder-tree/folder-tree-extension';
export * from './lib/components/folder-tree/folder-tree-crud-capability';
export * from './lib/components/folder-tree/folder-tree-crud.component';
export * from './lib/components/folder-tree/folder-context-menu.component';
export * from './lib/components/folder-tree/folder-new-folder-dialog.component';
export * from './lib/components/folder-tree/folder-rename-dialog.component';
export * from './lib/components/folder-tree/folder-trash-confirm-dialog.component';
export * from './lib/components/folder-tree/folder-name-validation';
export * from './lib/components/asset-grid/asset-grid.component';
export * from './lib/components/asset-grid/asset-open-handler';
export { provideFolderScreen } from './lib/shells/browse-shell/browse-screen';
export { provideViewerBar } from './lib/shells/preview-shell/preview-screen';
export * from './lib/shells/host-way-back';
export * from './lib/components/asset-grid/asset-context-menu';
export { rememberRustGridChoice } from './lib/components/rust-grid/rust-grid.pref';
export * from './lib/components/asset-thumb/asset-thumb.component';
export * from './lib/components/inline-rename-field/inline-rename-field.component';
export * from './lib/components/drop-zone/drop-zone.component';
export * from './lib/components/image-canvas/image-canvas.service';
export * from './lib/components/image-canvas/photo-frame-handoff.service';
export * from './lib/components/image-canvas/photo-rect';
export { watchDevicePixelRatio } from './lib/components/image-canvas/image-canvas.zoom-density';
export { resolveCanvasImageExtent } from './lib/components/image-canvas/image-canvas.crop';
export * from './lib/components/image-canvas/image-canvas.component';
export * from './lib/components/filmstrip/filmstrip.component';

// Deep links (responsive-program #624) — maple:// scheme + HTTPS
// shim resolved to Angular Router navigations.
export * from './lib/deep-link/deep-link.service';

// Timeline view (web — Self-Hosted only).

// #1606 — Batch Metadata web UI (M2)
export * from './lib/batch-metadata/batch-metadata.types';

// #2637 — Inline single-asset rename (grid cell / info panel double-click, F2).
export * from './lib/workspace/capabilities/asset-rename-capability';

// #2644 — Drag assets onto the folder tree to move or copy. Shared
// components (`asset-grid`, `folder-tree`) depend on `DragMoveCapability` /
// `DRAG_MOVE_CAPABILITY`, not `DragMoveService`, directly — same rationale
// as `ASSET_RENAME_CAPABILITY` above. `provideSelfHostedWorkspace()`
// (`self-hosted-workspace.providers.ts`) is the only place that overrides
// the token with `useExisting: DragMoveService`.
export * from './lib/workspace/capabilities/drag-move.types';
export * from './lib/workspace/capabilities/drag-move-capability';
export * from './lib/workspace/capabilities/drag-move-platform';
export * from './lib/workspace/capabilities/asset-drag-data';
export * from './lib/components/drag-move/drag-move-collision-dialog.component';
export * from './lib/components/drag-move/drag-move-summary-banner.component';

// #2652 — Trash pseudo-node (list/restore/delete-permanently). Same
// non-`@defer`red, physical-separation shape as the batch-rename dialog
// right above: `TrashPanelComponent` is mounted directly (no `@defer`) by
// Self Hosted's `SelfHostedBrowseContentComponent`, which lives entirely
// under `projects/maple` and is never reachable from Hosted's build graph —
// plain tree-shaking keeps it (and `TrashApiService`'s asset/folder-trash
// routes) out of Hosted's shipped bundle. The trigger site (the folder-tree
// Trash row) is shared, so IT depends on `TrashCapability`/
// `TRASH_CAPABILITY` only — never `TrashService` or `TrashPanelComponent`
// directly.
export * from './lib/workspace/capabilities/trash.types';
export * from './lib/workspace/capabilities/trash-capability';
export * from './lib/components/trash-node-row/trash-node-row.component';

// M2 — Unified library addressing (MapleAddress + LibrarySource strategy).
export * from './lib/addressing/maple-address';
export * from './lib/addressing/library-source';
export * from './lib/addressing/fs-access-library-source';
export * from './lib/addressing/library-slug-registry';
export * from './lib/addressing/route-address';

// #1995 — Hosted-mode `maple_id` derivation (byte-for-byte port of the
// server's src/api/src/indexer/id.ts) + its IndexedDB id cache. NOT exported:
// `maple-id-fallback.worker.ts` (only reachable via a runtime
// `new Worker(new URL(...))` call — see its own module doc, and
// `raw-wasm-init.ts`'s module doc, for why a file that imports
// `pkg/raw_wasm` can't be part of this ng-packagr-built barrel).
export * from './lib/addressing/maple-id';
export * from './lib/addressing/captured-at';
export * from './lib/addressing/maple-id-fallback.types';
export * from './lib/addressing/maple-id-fallback-hasher.service';
export * from './lib/addressing/maple-id-cache';
export * from './lib/addressing/exif-reader.service';
export * from './lib/addressing/hosted-maple-id.service';

// Ports a server-backed host provides (docs/web.md lists them; tools/check_web_ports.py
// holds this file to that table), and the types their signatures name.
export * from './lib/workspace/workflow-variant-server';
export * from './lib/editor/presets/preset-server';
export * from './lib/lens/lens-profile-server';
export * from './lib/masks/subject-mask-server';
export * from './lib/editor/copy-paste/persisted-batch-sync';
export * from './lib/export/export-recipe-server';
export type {
  SidecarWorkflow,
  WorkflowHistoryEntry,
  WorkflowSnapshot,
} from './lib/generated/workflow.generated';
export type { WorkflowVariantSidecar } from './lib/xmp/workflow-variant-store.service';
export type { LensProfileInventory } from './lib/lens/lens-profile.types';
export type {
  AdjustmentTransferRequest,
  WhiteBalanceBaseline,
} from './lib/editor/copy-paste/adjustment-transfer';
export type { BatchProgress, BatchSummary } from './lib/editor/copy-paste/batch-sync';
export type { RecipeQueueRecord } from './lib/export/export-recipe-store';
export type { StackFile, StackWire } from './lib/models/asset-stack';

// What a server-backed host builds on beyond the ports: the library's state
// classes it reads and refreshes, and the model, transfer and cache helpers
// its own server services share with the editor. Nothing in the browser-only
// app imports these; `state/server-host-surface.spec.ts` holds them here.
export { LibraryStore } from './lib/state/library-store.service';
export { LibrarySelection } from './lib/state/library-selection.service';
export { XmpAdjustmentRestoreService } from './lib/xmp/xmp-adjustment-restore.service';
export { BatchPreviewService } from './lib/editor/copy-paste/batch-preview.service';
export { PRIMARY_VARIANT_ID } from './lib/generated/workflow.generated';
export {
  CURRENT_WHITE_BALANCE_SCALE_VERSION,
  TRANSFER_XMP_ATTRIBUTES,
  TRANSFER_XMP_ELEMENTS,
} from './lib/generated/adjustment-transfer.generated';
export { whiteBalanceCorrection } from './lib/editor/copy-paste/adjustment-transfer';
export { cacheLensProfile, lensProfileDigest } from './lib/lens/lens-profile-cache';
export {
  MAX_CONCURRENT_THUMB_LOADS,
  MULTIPLEXED_THUMB_LOADS,
  thumbLoadBound,
} from './lib/state/thumb-load-bound';
export { stackFromSearchWire, stackTiles } from './lib/models/asset-stack';
export type { SearchStackWire, StackCompanion, StackTile } from './lib/models/asset-stack';
