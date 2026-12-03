# Web (Angular workspace)

`src/web/` is one Angular 21 workspace: the **`maple-syrup`** app and the two libraries it is built from, **`maple-ui`** (the design system) and **`maple-editor`** (the editor and browse code, built on `maple-ui`). `maple-syrup` is the Hosted client at mapleeditor.com: browser-only, no server, no account — it opens files and folders through the File System Access API and does everything locally, running the full Rust RAW pipeline in the browser: a Web Worker loads the `raw-wasm` bundle and renders either through WebGPU (a persistent GPU session presenting straight to an `OffscreenCanvas`) or through the WASM-CPU fallback.

The Self Hosted client (maple.lawrence.io), which talks to the Maple server, lives with that server in the GitLab repository `maple/just-maple` (#6301) and builds on the same `maple-editor`. That is why the library still carries the Self Hosted services, `provideSelfHostedWorkspace()` and the HTTP library source described below: Hosted never activates them, and `bun run check:hosted-capabilities` keeps them out of its bundle.

## The Hosted app

|                       | `maple-syrup` (Hosted)                                |
| --------------------- | ----------------------------------------------------- |
| Source root           | `src/web/projects/maple-syrup/`                       |
| Dev port              | 4200 (`ng serve maple-syrup`)                         |
| Library source        | `FsAccessLibrarySource` → File System Access API      |
| Root route            | Landing page with "open photo" / "open folder"        |
| Auth                  | none — no auth surface exists                         |
| Service worker config | `ngsw-config.hosted.json` (app shell only)            |
| Build output          | `dist/maple-syrup/browser/`, uploaded to blob storage |

The fork happens in the app's `app.config.ts` via `provideSelfHostedWorkspace()` / `provideHostedWorkspace()` (`projects/maple-editor/src/lib/workspace/`). Those set `LIBRARY_BACKEND` (`'self-hosted' | 'hosted'`), pick the `LIBRARY_SOURCE` implementation, and — for Self Hosted only — wire capability tokens for asset rename, drag-move, trash, folder CRUD and batch rename. Hosted provides `null` for the server-side tokens, so the components that depend on them never activate and the services behind them never enter Hosted's import graph.

### Routes

Hosted has `/browse/:slug/**`, `/edit/:slug/**` (the canvas-first editor), `/view/:slug/**` (a fast static-image preview with no canvas or WASM), the landing page and `/maple-ui`. It has no search, settings or auth routes at all.

The app registers `/protocol-handler`, declared in its `manifest.webmanifest`: the browser rewrites a `web+maple://…` link into `?url=…`, and `ProtocolHandlerComponent` decodes it back into a canonical Angular route.

### The Maple UI gallery page

Hosted serves the design-system catalog at `/maple-ui` (`projects/maple-syrup/src/app/maple-ui-page/`). Token tables render live from the codegen-generated `MAPLE_UI_*` tables; the per-component contract cards render the actual markdown from `docs/design/maple-ui/components/*.md`. Those files are **not** listed in `angular.json` — they are copied into `projects/maple-syrup/public/assets/maple-ui-docs/` (plus a generated `manifest.json`) by `scripts/sync-maple-ui-docs.mjs`, which runs from the `prestart:syrup` / `prebuild:syrup` hooks. The copies are gitignored build artifacts; `bun run maple-ui:check` verifies they match the source. `MapleUiDocsService` fetches the manifest and then each `.md` at runtime. See [unified-component-catalog](unified-component-catalog.md).

## `maple-ui`

The Maple UI design system lives in `projects/maple-ui/src/lib/` and is exported from its `public-api.ts` under the `@maple-ui` path alias. It imports nothing from `maple-editor` or `maple-syrup`; `tools/check_web_layers.py` (the `ui-architecture` CI job) fails a file that does. `maple-editor`, `maple-syrup` and the e2e suites import it by the alias.

There are two more entry points, each for a case where importing from `@maple-ui` would load the whole design system:

- **`@maple-ui/util`** (`projects/maple-ui/src/util.ts`): the helpers that depend on nothing (typed local storage, IndexedDB open, error message, natural sort, filename extension). They are exported only from here. Services, Web Workers and the Vite e2e harnesses import them without pulling in a component; a worker that loaded the components would fail, because Angular's platform code cannot run there uncompiled.
- **`@maple-ui/export-modal`** (`projects/maple-ui/src/export-modal.ts`): one component on its own. A component used inside an `@defer` block is loaded by a dynamic import of the module it was imported from; imported from `@maple-ui`, that would be the whole design system, and the Hosted eager bundle grows by about 650 KB (`bun run check:hosted-capabilities` fails). A deferred design-system component therefore needs an entry point like this one.

The Vite harnesses under `e2e/` take all three aliases from `tsconfig.json` through `e2e/vite-maple-aliases.ts`, so a new alias needs no change there.

| Area                                                                                                           | What's in it                                                                                                  |
| -------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| `ui/`                                                                                                          | The `mui-*` components, atoms through pages, with the shared `internal/` helpers                              |
| `icons/`                                                                                                       | `MapleIconComponent`, the icon registry and the tool glyph shapes                                             |
| `tokens.ts`, `motion.ts`, `layout-service.ts`                                                                  | Token and motion values for TypeScript, and the breakpoint service                                            |
| `styles/`, `tokens.scss`, `pro-tokens.scss`, `motion.scss`, `safe-area.scss`, `base-chrome.scss`, `fonts.scss` | Tailwind theme, generated tokens, shared chrome classes                                                       |
| `generated/`                                                                                                   | Codegen output from `raw-core`: `ui-tokens.ts`, `airport-tokens.ts` and their `.scss` partials                |
| `util/`                                                                                                        | Dependency-free helpers: typed local storage, IndexedDB open, error message, natural sort, filename extension |

The font and brand files the styles refer to are still under `projects/maple-editor/src/assets/`.

## `maple-editor`

The editor, browse and workspace code lives in `projects/maple-editor/src/lib/` and is re-exported from `public-api.ts` under the `@maple-editor` path alias. The top-level areas:

| Area                                                                                             | What's in it                                                                                                                                                                                                                                                  |
| ------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `shells/`                                                                                        | `BrowseShellComponent`, `EditorShellComponent`, `PreviewShellComponent`, `RootShellComponent`, protocol/file-handler landing components                                                                                                                       |
| `components/`                                                                                    | Feature components: `asset-grid`, `image-canvas`, `filmstrip`, `folder-tree`, `crop-overlay`, `develop`, `scopes`, `map-view`, `timeline-view`, `library-picker`                                                                                              |
| `editor/`                                                                                        | Editor state service, tool model, sub-params, presets, copy/paste of adjustments                                                                                                                                                                              |
| `state/`                                                                                         | `LibraryStateService`, `LibraryStoreService`, thumbnail queue and caches, selection, timeline state                                                                                                                                                           |
| `addressing/`                                                                                    | `MapleAddress` (`slug:relPath`), Maple-ID hashing and cache, library slug registry, the `LIBRARY_SOURCE` contract and its browser-folder implementation                                                                                                       |
| `raw-pipeline/`                                                                                  | The render worker, its service facade, WASM init, GPU gate, image utilities                                                                                                                                                                                   |
| `xmp/`                                                                                           | Parser, serializer, canonical writer, passthrough, sidecar store and IndexedDB cache                                                                                                                                                                          |
| `maple-cache/`                                                                                   | The `.maple/` folder cache protocol (index, thumbs, previews) used by Hosted                                                                                                                                                                                  |
| `workspace/`                                                                                     | The Hosted / Self Hosted provider sets and capability policy; the `LIBRARY_BACKEND` and `API_BASE_URL` tokens; `capabilities/` (the trash, drag-move and rename capability tokens and types); `server-api.types.ts` (the server model types the editor reads) |
| `generated/`                                                                                     | Codegen output from `raw-core` — adjustment model, adjustment tables, color matrices, film catalog, UI tokens (`.ts` and `.scss`)                                                                                                                             |
| `folder-access/`, `film/`, `export/`, `info/`, `batch-metadata/`, `sw/`, `models/`, `deep-link/` | Smaller feature and support areas                                                                                                                                                                                                                             |

### Ports a server-backed host provides

The library holds no HTTP client code for a server. It reaches a server only through the ports below; Hosted provides none of them (or a browser implementation), and a server-backed app such as Just Maple provides its own implementations from its own repository.

| Token                                            | Defined in                                                                        | What the host supplies                                                                                                                                                       | Without it (Hosted)                          |
| ------------------------------------------------ | --------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------- |
| `LIBRARY_BACKEND`                                | `workspace/library-backend.token.ts`                                              | `'self-hosted'`                                                                                                                                                              | `'hosted'`                                   |
| `WORKSPACE_CAPABILITIES`                         | `workspace/workspace-capabilities.ts`                                             | `SELF_HOSTED_WORKSPACE_POLICY`                                                                                                                                               | `HOSTED_WORKSPACE_POLICY`                    |
| `LIBRARY_SOURCE`                                 | `addressing/library-source.ts`                                                    | Folder listing, image, thumbnail and preview bytes by address                                                                                                                | `FsAccessLibrarySource` (the browser folder) |
| `SERVER_LIBRARY_IO`                              | `workspace/server-library-io.ts`                                                  | Registered folders, thumbnails and RAW bytes by asset id, histogram, display config, and whether the user may browse files, and the camera white balance a batch paste needs | `null`                                       |
| `SERVER_PATH_MEDIA`                              | `workspace/server-library-io.ts`                                                  | Thumbnails and previews for assets addressed by absolute server path                                                                                                         | `null`                                       |
| `SERVER_WORKSPACE_PERSISTENCE`                   | `workspace/workspace-persistence.ts`                                              | Sidecar read, write, snapshot, commit and restore, and preview upload                                                                                                        | `null`                                       |
| `WORKFLOW_VARIANT_SERVER`                        | `workspace/workflow-variant-server.ts`                                            | Listing and creating workflow variants                                                                                                                                       | not provided                                 |
| `ASSET_RENAME_CAPABILITY`                        | `workspace/capabilities/asset-rename-capability.ts`                               | Inline rename, with collision handling                                                                                                                                       | a no-op that says why rename is unavailable  |
| `DRAG_MOVE_CAPABILITY`                           | `workspace/capabilities/drag-move-capability.ts`                                  | Drag-to-folder moves                                                                                                                                                         | a no-op                                      |
| `TRASH_CAPABILITY`                               | `workspace/capabilities/trash-capability.ts`                                      | Trash counts and the Trash node                                                                                                                                              | a no-op                                      |
| `FOLDER_CRUD`                                    | `components/folder-tree/folder-tree-crud-capability.ts`                           | New folder, rename and move to Trash on a library folder                                                                                                                     | `null`: the row menu never opens             |
| `PRESET_SERVER`                                  | `editor/presets/preset-server.ts`                                                 | User presets kept on the server                                                                                                                                              | `null`: presets live in IndexedDB            |
| `LENS_PROFILE_SERVER`                            | `lens/lens-profile-server.ts`                                                     | Upload of an imported lens profile and download of its bytes by digest                                                                                                       | `null`                                       |
| `SUBJECT_MASK_SERVER`                            | `masks/subject-mask-server.ts`                                                    | People detection and mask rasters by digest                                                                                                                                  | `null`                                       |
| `PERSISTED_BATCH_SYNC`                           | `editor/copy-paste/persisted-batch-sync.ts`                                       | Server-side batch paste jobs                                                                                                                                                 | not provided                                 |
| `EXPORT_RECIPE_SERVER`                           | `export/export-recipe-server.ts`                                                  | Server-side export recipes                                                                                                                                                   | not provided                                 |
| `FOLDER_TREE_EXTENSIONS`, `INFO_PANEL_EXTENSION` | `components/folder-tree/folder-tree-extension.ts`, `info/info-panel-extension.ts` | The host's own sidebar and Info panel additions, and a view under the selected folder's row (see below)                                                                      | `null`                                       |
| `ASSET_OPEN_HANDLER`                             | `components/asset-grid/asset-open-handler.ts`                                     | A photo open from the grid, offered to the host first (see below)                                                                                                            | `null`: the grid opens Preview               |
| `PREVIEW_VIDEO_ACCESS`                           | `shells/preview-shell/preview-video-access.ts`                                    | Video URLs for the preview                                                                                                                                                   | `null`                                       |

Every token in this table is exported from the library's entry point, with the interface it carries and the types its signatures name; `tools/check_web_ports.py` (the `ui-architecture` CI job) fails a row whose file is not exported.

Specs that exercise shared code in its server-backed mode use `provideInTestServerWorkspace()` (`workspace/testing/in-test-server-workspace.ts`), which answers these ports from a stand-in the spec supplies.

`tools/check_web_boundary.py` (the `ui-architecture` CI job) fails any import from the library into a server folder (`api/`, `auth/`, `trash/` and the other folders that used to hold the Self Hosted client) and any import of Angular's HTTP client in a source file. `HttpErrorResponse` is allowed, because a port may fail with one. There is no baseline.

`tools/check_web_reachability.py` (same job) fails a `maple-editor` source file that nothing reaches: not `maple-syrup`, an e2e suite, a workspace script, a repo tool, or a test of reachable code. A dead file is not kept alive by its own test. The Self Hosted screens and HTTP services were deleted on that basis (#6330, #6331); Just Maple keeps its own copy.

Every committed editor action in `editor/` is one `EditTransaction` (`editor/edit-transaction.ts`), the hand-mirror of Apple's `EditTransaction.swift`: a per-binding id, the action class (`adjustment`, `auto`, `crop`, `paste`, `preset`, `reset`, plus `mask` / `repair` / `variant` reserved), a user-visible description, the semantic before/after model, a deterministic sidecar diff (canonical XMP attribute keys and values from `XmpSerializerService.modelAttributes`, omit-on-default on both platforms), and the render-invalidation scope (`crop` / `develop` / `decode`). `EditorStateService.commit(kind, description)` opens one, `LibraryStateService.updateAdjustment` ticks are previews, and `endEdit()` — from `endGesture()`, from every discrete edit, or lazily at the next boundary (`commit`, `undo`, `redo`, `bind`) — closes it: a no-op is dropped, anything else is exactly one entry on the 32-deep ring, is handed to the library as the state the sidecar persists, and is announced through the CDK `LiveAnnouncer`. `edit-transaction.spec.ts` pins the diff and wire format byte-equal to Apple's `EditTransactionTests`; `editor-state.transactions.spec.ts` pins one entry per action class with a valid redo path.

### What else a server-backed host builds on

Ports are what the library asks a host for. A server-backed host also reaches into the library: its own services read and refresh the library's state, and share model, transfer and cache helpers with the editor. The browser-only app uses none of this, so nothing in this repository would notice it going missing, and an audit that removes unused code would remove it. It did once (#6346).

`maple-editor/src/lib/state/server-host-surface.spec.ts` holds it in place. It imports every name below through the entry points, the way a host does, and tests the state members. An export or a member that disappears fails that spec.

| What                                      | Names                                                                                                                                                                                                                                                    |
| ----------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Library state a host reads and refreshes  | `LibraryStore` (with `currentRegisteredFolder`, `apiIdFor`), `LibrarySelection`, and on `LibraryStateService`: `gridFolders`, `currentRegisteredFolder`, `apiIdFor`, `refreshFolderListing`, `refreshFolderChildren`, `reloadListings`, `clearSelection` |
| Display preference                        | `CanvasColorSpacePref.isExplicit`                                                                                                                                                                                                                        |
| Edits and batch paste                     | `XmpAdjustmentRestoreService`, `BatchPreviewService`, `PRIMARY_VARIANT_ID`, `TRANSFER_XMP_ATTRIBUTES`, `TRANSFER_XMP_ELEMENTS`, `CURRENT_WHITE_BALANCE_SCALE_VERSION`, `whiteBalanceCorrection`                                                          |
| RAW+JPEG stacks                           | `stackTiles`, `stackFromSearchWire`, and the types `StackTile`, `StackCompanion`, `SearchStackWire`                                                                                                                                                      |
| Thumbnails and lens profiles              | `MAX_CONCURRENT_THUMB_LOADS`, `MULTIPLEXED_THUMB_LOADS`, `thumbLoadBound`, `cacheLensProfile`, `lensProfileDigest`                                                                                                                                       |
| Drawing and drag helpers, from `maple-ui` | `PointerCaptureDragBase`, `isPointerDragMove`, `isPointerDragEnd`, `SizedCanvasPlotBase`, `beginSizedPlotDraw`, `watchAndDraw`, `resolveColor`, and the type `PlotFrame`                                                                                 |

| Slots in the library views | `FolderTreeExtensions.selectedFolderAccessory` and the type `SelectedFolderAccessoryInputs`, `ASSET_OPEN_HANDLER`, `provideAssetOpenHandler` and the type `AssetOpenHandler`, and `AssetGridComponent`'s `toolbar` input with the type `AssetGridToolbarMode` |

To add to this surface, export the name and add it to that spec in the same change. To remove from it, check the host first.

### Slots in the library views

A host builds its browse screen from the library's components and cannot edit their markup, so what it adds or changes goes through the three slots below, the web side of Apple's `LibraryHostSlots` ([apple-modules.md](apple-modules.md)). Each is off by default, and with none set the tree and the grid render exactly as Maple draws them; Hosted sets none. `folder-tree.component.spec.ts` and `asset-grid-host.spec.ts` cover both cases.

**A view under the selected folder's row.** `FolderTreeExtensions.selectedFolderAccessory`, next to the existing `header` and `body`, is a component drawn under the selected row of the folder tree, before its child folders (Apple's `selectedFolderAccessory`). It receives the row as inputs (`SelectedFolderAccessoryInputs`): `address`, the same value as `LibraryStateService.selectedSourceId()`, and `depth`, 0 for a library root. A row indents 16px per depth, so content that reads as the folder's children sits at `depth + 1`. It moves with the selection and is not drawn while the selection is not a tree folder.

```ts
@Component({ selector: 'host-folder-items', template: '…' })
class FolderItemsComponent {
  readonly address = input.required<string>();
  readonly depth = input.required<number>();
}

provideFolderTreeExtensions({
  header: HostHeaderComponent,
  body: HostBodyComponent,
  selectedFolderAccessory: FolderItemsComponent,
});
```

**A photo open the host may handle.** `ASSET_OPEN_HANDLER` is asked, with the `Asset`, when a photo in the grid is opened: a plain click on a tile, or Enter on the focused photo in Browse. Returning `true` means the host handled it and the grid does not open Preview; the photo is selected either way. Selection gestures (Cmd/Ctrl-click, Shift-click, any click in Select mode) are never offered. `provideAssetOpenHandler` takes a factory that runs in an injection context, so the handler can use the host's services (Apple's `onOpenAsset`).

```ts
provideAssetOpenHandler(() => {
  const cards = inject(HostCardStore);
  return (asset) => cards.openBesideGrid(asset);
});
```

**How much toolbar the grid shows.** `<app-asset-grid [toolbar]="…">` takes an `AssetGridToolbarMode`. `full` (the default) is Maple's toolbar. `compact` fits a one-column grid: sort and filter as icon buttons, named and titled with their current value, and the bare count, with the full count in its title and for screen readers; the breadcrumb and the size slider are left out. `hidden` leaves the toolbar out. The filter's empty-state announcer stays in every mode.

```html
<app-asset-grid [toolbar]="narrow() ? 'compact' : 'full'" />
```

### Live Photo tiles and clip playback

Self Hosted only (#5541): a folder listing entry carrying `livePhoto: { role, partner }` (see [api.md](api.md) § Live Photo pairs) becomes an `Asset` with `livePhoto: { role, partnerId }`, where `partnerId` is the same address with the final filename replaced. The still and the clip stay two grid tiles. Both show a `LIVE` pill in the top-left badge slot, styled like `HIDDEN`. The clip tile also shows a Play button, projected into `mui-media-cell`'s `mediaCellFooter` slot because that slot sits outside the cell's own button. Pressing it mints a tokenized `/api/video/...` URL (the token is read at that moment, as for Full image) and mounts a muted, inline `<video>` over the tile; the video unmounts on end, on error, on a second press, or when it is clicked, and none of those open Full image. No video element or request exists until Play is pressed. Maple Hosted has no listing field, so it shows neither.

In Full image the clip opens as an ordinary video asset. The still reuses the Motion Photo control (`PreviewMotionClip`): when the still is paired it offers `Live` and plays the partner clip through `/api/video` with no `HEAD` probe, since the listing already reported the partner; any other JPEG or HEIC keeps the `Motion` control and its `HEAD /api/motion` probe.

### RAW+JPEG stack tiles

Self Hosted only (#5846, web slice of #5050). The services named below (`SearchService`, `StackPreferenceService`, `StackPairOpsService`) live in Just Maple since #6331; this section describes the behaviour the shared tiles support. The server folds a pair only for a request that carries `stack=1` (see [server-api.md](server-api.md), the `stack` query parameter); the `stack_raw_jpeg` display setting is the user's preference, which `StackPreferenceService` (`stack/stack-preference.service.ts`) reads once per session from `GET /api/display/config` (default on, also when an older server omits it). `HttpLibrarySource.listFolder` sends `stack=1` iff that preference is on. A folded listing entry carrying `stack: { companion }` becomes an `Asset` with `stack: { companion: { id, name, ext, size } }`, where `id` is the JPEG's address, and the RAW's own `size` is read from the listing too. The JPEG is absent from `images`, so the grid renders one `<maple-asset-tile>` with a `RAW+JPEG` pill in the top-left badge slot. `stack` takes part in the folder-reload equality (`sameStack`), so a changed pairing re-renders the tile.

The tile carries no filename caption; the media cell keeps the filename as its accessible name. F2 on the focused tile opens the inline rename field over that tile (`maple-asset-tile`, deferred until first used); the Info pane's filename row (`app-info-filename-row`) opens the same field on double-click and is where every asset's filename is read. For a stacked asset the Info pane adds a **Files** section (`app-info-stack-files`): the RAW, marked Primary, and the JPEG, each with name, type and size.

Timeline and search hits are folded too (#5849) when the request carries `stack=1`, which `SearchService` and the map clusters client send iff the stacking preference is on (`StackPreferenceService`): a RAW hit carries `stack: { companion }` with the companion's asset `id`, `path` and `mtime` besides the listing fields (`SearchStackWire`). The Timeline month grid and the search results grid show the same `RAW+JPEG` pill on it (top-left; on the Timeline above a `HIDDEN` badge). Selecting a Timeline photo hydrates its `Asset` with the stack through `stackFromSearchWire`, keyed by the companion's address as the listing keys it, so the Info pane's **Files** section lists both files and a rename from Preview/Info carries the JPEG. Rename is the only file action reachable from the Timeline; move and trash run from the Library grid, and `TrashService` reads the companion off every loaded asset, not only the open folder's. The hit is the server's current pairing, so a hit without a stack clears one the asset kept from an earlier folder listing. A companion whose library has no slug has no address and is left off. A search hit opens through its address, and the preview loads its folder's listing, which brings the stack.

A pair is one tile. On a server that advertises `stack_pair_ops_supported: true` on `GET /api/display/config`, each operation below is one request (`StackPairOpsService`, `stack/stack-pair-ops.service.ts`, which caches the flag per API base for the session): rename and drag-move/copy send `companion_id` (with `companion_collision`, `skip` unless the JPEG's own prompt chose Replace), batch rename sends the parallel `companion_ids`, and trash sends `DELETE /api/assets/:rawId?intent=trash&companion=<jpegId>`. The server then lands both files or neither — a taken JPEG name comes back as a skipped outcome naming it via `collision_filename`, a missing JPEG as 404 `missing: "companion"`, and an already-trashed stack as the usual 409, which the trash queue still reports as already trashed. An older server (flag absent or false) keeps the two-call path: the queues carry the pair as one item (`StackTile` in `models/asset-stack.ts`), count it as one tile in their summaries, the RAW goes first and the JPEG follows only once the RAW's outcome is known, to the RAW's resulting stem with its own extension (`companionFilenameFor`), always with `collision: 'skip'`. On either path a collision choice made for the RAW is never applied to the JPEG:

- **Replace** on the RAW's prompt replaces only the file that prompt named. If the JPEG's target is taken, a second prompt names the JPEG and offers Skip or Replace; on a pair server nothing has moved yet, so Skip skips the whole tile, while on the older path Skip leaves the JPEG under its old name, apart from the RAW, and the summary (move) or the open field (rename) says so.
- **Keep Both** picks one `<stem>.N` (the server's suffix shape) that is free for the RAW, the JPEG and their shared `.xmp` before either file is sent (`freePairFilename`), from the destination's unfolded listing (`FolderOccupancyService`, which names images, plain files, sidecars and sub-folders). Both files are then sent with `skip`, so a name taken in the meantime comes back as a prompt, never an overwrite.
- **Move and Move to…** (`DragMoveService`): a RAW that is skipped or fails leaves its JPEG where it is. On the older path a JPEG that does not follow is a failure in the summary naming both files.
- **Rename** (`AssetRenameService`): on the older path, after the RAW lands, the field moves to the RAW's new id, so the JPEG's prompt or error stays visible; the listing is re-pulled once the JPEG has an outcome.
- **Batch rename** applies the template to the RAWs. The preview lists each JPEG right after its RAW under the name it will take. On a pair server each stack's JPEG id rides in `companion_ids` and the server renames the pair (the result's `companion_new_filename` becomes the JPEG's row; a stack whose JPEG cannot be resolved is skipped with both files kept); on an older server each relocated RAW's JPEG then follows (`batch-rename-companions.ts`), so a `{n}` template cannot put the pair on two stems. Under Skip or Replace a taken JPEG name leaves the JPEG under its name and the result row names it; under Keep Both or Auto-suffix the pair moves on together to the first `<stem>.N` free for both. The summary counts tiles: a pair whose JPEG did not follow counts as skipped or failed.
- **Trash** (`TrashService.trashAssets`): on a pair server one DELETE trashes the pair under one stem; on an older server the RAW first, the JPEG only if the RAW went. The companion is read from every loaded asset (`LibraryStateService.assets()`), not only the open folder's.
- **Export** acts on the selected tile's asset, which is the RAW; the companion is not an asset and is never exported. Restoring from the Trash panel works per file: the JPEG is its own trash item.

Settings → Account carries **Show one image for RAW+JPEG pairs**, bound to `stack_raw_jpeg` in `GET/PUT /api/display/config` next to **Show Hidden Images**; it shows On when the server omits the field, and a failed load or save is shown under the toggles. A successful change updates `StackPreferenceService` and calls `LibraryStateService.reloadListings()`, which clears the cached folder listings (they were fetched under the old setting) and re-pulls the open folder.

### Colour grading and curves UI

`components/develop/` holds three colour surfaces that write straight into `AdjustmentModel` through `LibraryStateService.updateAdjustment`. `color-grading-panel` draws the four wheels, the `Blending` slider and the tonal-zone strip: `computeZoneWeights` mirrors the stage's smoothstep windows (checked against shared goldens), and dragging a pivot rounds to three decimals, snaps to the 0.564622 anchor within 0.005 as `raw-core` does, then clamps, so a drag to the end writes the default rather than 0.565. `tone-curve` adds three diamond split handles on the parametric axis (`tone-curve-splits.ts`: authoring clamps `[10, 70]`, `[20, 80]`, `[30, 90]` with a 5-unit gap) and the `Per-Channel | Ratio-Preserving` toggle. `color-curves-ribbon` is the `8-Band Mixer | Color Curves` switch inside the HSL section: six curve pills, a horizontal ribbon with knot handles (Hue vs Hue limits the slope between knots), six hue anchors, Lock Skin, and the eyedropper, which arms `CanvasPickService` and asks the render worker's `sample_color_curve_from_bytes` for the stage-input colour at the picked point.

## Conventions

Angular 21.2, TypeScript 5.9, `strict` plus `strictTemplates` / `strictInjectionParameters` / `strictInputAccessModifiers` (`src/web/tsconfig.json`). Both apps run **zoneless** (`provideZonelessChangeDetection()`), so change detection is driven by signals rather than Zone.js patching. Components are standalone with explicit `imports`, use `input()` / `output()` and signals for state, and keep `.ts` / `.html` / `.scss` in separate files. Route-level code splitting uses `loadComponent`; capability-gated widgets use `@defer` so their chunks stay out of the eager graph. Details and rationale are in [best-practices](best-practices.md).

Styling is **Tailwind v4** through PostCSS (`src/web/postcss.config.json` registers `@tailwindcss/postcss`; each app's `styles.scss` starts with `@use 'tailwindcss'`). `projects/maple-ui/src/lib/tokens.scss` holds the `@theme` block, which both registers Tailwind theme values and emits the matching `--color-*` / `--font-*` custom properties at `:root`; the hex values themselves come from `raw_core::ui_tokens` via `generated/_ui-tokens.scss`. The universal reset in each app entrypoint is wrapped in `@layer base` — unlayered, it would outrank every Tailwind utility and silently zero out spacing classes.

`projects/maple-ui/src/lib/styles/TAILWIND-CONVERSION.md` is the binding recipe for porting a component off SCSS. Its load-bearing rules: map tokens to utilities via the table there rather than guessing; when two states share a CSS property, resolve the precedence in **one** `computed()` string instead of layering conditional utility classes of equal specificity (Tailwind's emitted order is not a template-level guarantee); keep marker classes that a spec or an external selector asserts on; and remember that bare `text-xs`/`text-sm`/`text-base` also set `line-height`. The only SCSS allowed to remain is `@keyframes` and pseudo-elements that need `content` plus absolute geometry.

## The render worker

`projects/maple-editor/src/lib/raw-pipeline/raw-pipeline.worker.ts` is a module Web Worker that owns the WASM instance. `RawPipelineService` (same directory) lazily creates it, assigns each request a numeric id, and resolves the matching promise when the reply arrives. Every decode is off the main thread. The one WebAssembly module the main thread loads is the canvas zoom model (`pkg/canvas/`, about 60 KB, unthreaded), because a gesture needs its answer inside the same event; see [zoom](zoom.md#web). The worker handles these request kinds: `decode`, `develop-non-raw`, `decode-scene-linear`, `open-session`, `render-session`, `close-session`, `set-film-lut`, `resolve-imported-wb`, `auto-adjust`, `sample-wb`, `export`, `native-detail` / `close-native-detail`, and `register-mask-raster` / `release-mask-raster`.

### Two render paths

The **persistent GPU live session** is the fast path. `open-session` transfers an `OffscreenCanvas` into the worker and constructs a wasm-side `WebLiveSession`, which runs the capture decode once (#5379; the RAW in the fixed as-shot basis, see [pipeline](pipeline.md#the-capture-decode-5377)), uploads it, configures the WebGPU surface, retags it `display-p3`, and presents the first frame. `render-session` re-renders for an edit and presents again — no CPU readback at all. White balance, the camera profile, Oklab highlight recovery and the exposure gain run as the decode's creative stage, which the session holds next to the upload: a tick derives its plan in Rust from the interned profile tables, so it adds no WASM boundary crossing and no allocation, and a white-balance drag re-decodes nothing. The canvas colour space is never assumed: `WebLiveSession` reads back what the browser actually configured via `getConfiguration()` and reports it (`display-p3`, `srgb`, or `unknown`) on every open and render reply. The surface shows the PRESENTED frame, not the sensor frame: EXIF orientation, then manual perspective in display framing, then the user crop (`CropPresentation`), folded into one present homography (`web_live_geometry.rs`, the same composition the native resident present uses); an off-axis crop over active perspective is the exception, resampled as a second stage in the shader (`PresentGeometry::from_stages`) exactly as the CPU tail does. A crop change resizes the canvas and surface in place and the reply carries the new dimensions, which the editor records as the painted frame so layout follows the cropped aspect; the resident image and every pipeline persist, and the crop tool armed shows the full frame as before. `set-film-lut` loads or clears the session's film-look grid, taking effect on the next render tick. Only one image is live at a time; `raw-pipeline.session-handler.ts` serializes every session operation on a promise chain, because wasm-bindgen holds a `&mut self` borrow across a render's awaits and a second overlapping call throws "recursive use of an object detected".

Mask overlays use the same inverse crop/manual-geometry projection as the presented frame. Their weight tint stays transparent wherever either the crop-only point leaves the intermediate display frame or the final projection leaves the source image. Eyedroppers reject these empty regions rather than sampling a source pixel that inverse geometry happens to bring back inside the frame.

Mask and retouch pointer edits also reject these empty regions. A brush stroke skips the rejected sample, resets its segment history, and starts a new segment on re-entry rather than painting across the gap; a rejected release adds no dab.

Shared overlay placement defaults to crop-only mapping into the post-perspective frame. Masks and retouch explicitly opt into source-frame mapping, which also undoes manual geometry. Guided geometry keeps post-perspective/pre-crop endpoints because its Rust solver undoes the current perspective itself; color-curve sampling follows the same crop-only caller contract, while white-balance and mask-range picks require source-frame coordinates.

The **one-shot decode** path serves everything else, and `raw-pipeline.decode-route.ts` picks between four WASM entries in a fixed precedence:

| Route   | Entry                    | When                                                            |
| ------- | ------------------------ | --------------------------------------------------------------- |
| `gpu`   | `render_bytes_gpu`       | unsized, no film LUT, request opts in, and `'gpu' in navigator` |
| `sized` | `render_bytes_sized`     | a `maxLongEdge` cap was requested                               |
| `film`  | `render_bytes_with_film` | an unsized request carries a film LUT                           |
| `cpu`   | `render_bytes`           | everything else                                                 |

`film` deliberately outranks `gpu`: there is no film-aware one-shot GPU entry, only the persistent session carries a loaded look. If the GPU adapter fails at runtime the worker retries on the CPU through the _sized_ entry at the same default cap the GPU call would have used — an unsized retry would ask for the full sensor and, on a large one, blow the WASM memory ceiling.

`ImageCanvasComponent` drives the sizing. `image-canvas.two-phase.ts` implements the fast/refine scheduler: every adjustment tick renders immediately at viewport resolution (element size × device pixel ratio), coalesced latest-wins with a generation counter dropping superseded results; a 150 ms trailing debounce then refines toward native resolution when zoomed in, and is skipped at fit because the refine target equals the fast target there. On the GPU live path the refine pass is skipped entirely — per-tick cost is just uniforms plus a dispatch. See [zoom](zoom.md).

### Kill switch and fallbacks

`GpuLiveRenderGate` combines a build-time injection token (`GPU_LIVE_RENDER_ENABLED`, default `true`) with a DB-backed operator setting fetched from `GET /api/render/config`. Most restrictive wins: a build providing `false` is unconditionally off, and a browser that has never seen a setting defaults to on. `RenderConfigService` refreshes on startup and polls once a minute, so an operator flip reaches already-open tabs without a reload; the gate is read per request, so the flip lands on the next decode or session open. The last applied value is cached in `localStorage` and read back **synchronously** in the gate's field initializer — that is what makes it a real kill switch: once a browser has seen "off" it starts up off even if the API is unreachable.

Beyond the operator switch, the worker falls back on its own whenever the runtime can't deliver: no `navigator.gpu`, a bundle built without the `gpu` feature (`render_bytes_gpu` and `WebLiveSession` are read off the module namespace with `Reflect.get` and existence-checked, so one build works against both bundles), or a failed `requestAdapter()`. `ImageCanvasGpuPresent` adds a per-session check: after the first GPU present the worker reads the canvas back, and if it is all-black while a scope snapshot succeeded, the present failed — the session is torn down, GPU is skipped for the rest of the page session, and the component reverts to the 2D path with a `GpuFallbackNoticeService` notice.

Because the GPU path never produces CPU-side pixels, the worker reads back a small downsampled RGB snapshot of each presented frame and folds it into the open/render reply so the histogram, waveform, parade and vectorscope have data. A readback miss leaves the scopes on their previous values rather than breaking them.

### Original comparison

The image canvas captures the opening adjustment model independently for each asset and selected workflow variant. Self Hosted waits for the actual initial sidecar read; Hosted uses the model hydrated before folder focus. Before/after and momentary before display this original intent with the current crop for registration. Comparing never updates the model, writes XMP, or changes the original file.

`image-canvas.comparison.ts` owns one viewport-sized bitmap, capped at 4096 pixels on the long edge. Comparison creates one lazy renderer worker, separate from the live canvas worker; a CPU baseline decode or export cannot block the GPU worker event loop. Cancelling, switching assets/variants, changing the render key, or destroying the component terminates this worker and releases its WASM heap. The CPU path uses the existing sized sRGB decode. The WebGPU path keeps its live scene and textures and composites the original above it through the 2D overlay; a display-P3 presentation uses the existing lossless, ICC-tagged CPU reference export for the original. The overlay itself uses display-P3 so tagged original pixels retain their gamut. The opening film look and decoded camera white-balance anchor remain part of the original render. Auto stays the default profile.

Crop and viewport changes coalesce for 150ms. Ordinary develop slider ticks and divider movement reuse the existing bitmap, with no comparison decode or worker request per tick. Generation guards close obsolete results after switching assets or variants. Preparation and failure are visible, with an explicit retry; unavailable original pixels never display the edited image as before. Component destruction closes the owned bitmap.

`e2e/workflow/comparison.spec.ts` exercises the shipping canvas and RAW worker on Hosted OPFS storage, through actual CPU and WebGPU paths. It compares opening, edited and original pixels, checks baseline reuse during live edits, switches a real named variant, and verifies unchanged primary XMP and original bytes. Additional photographic cases use `test_0017.dng` when present. Unit tests cover cancellation, film-look inputs, crop coalescing, hydration and failures. The canonical `test_0000.DNG` case checks its committed byte count and SHA-256, requests and verifies both sRGB and Display P3 GPU presentation, and alternates real exposure edits throughout baseline preparation. Its maximum edit-to-render acknowledgement must remain within the existing 50ms hard limit. The timestamp observes the canvas publishing `lastRenderedXmp` after an accepted GPU render, preserving every actual publication; animation-frame polling delay is reported separately rather than added to the acknowledgement. It also verifies comparison pixels and unchanged sidecar/original bytes. This local check does not establish the separate quiet reference-device input-to-present performance gate.

### Imported Auto white balance

The background estimate is enabled on the web: #5923 removes the temporary off-by-default staging flag introduced in #5882 now that render requests can preempt it on cross-origin-isolated pages.

A sidecar that names `crs:WhiteBalance="Auto"` without numbers keeps that intent in the store as `partialWhiteBalance`, and the first frame renders As Shot (#4669). After it paints, `image-canvas.imported-auto-wb.ts` sends one `resolve-imported-wb` request naming the worker session that holds the photo's bytes: the GPU live session by its `open-session` id, or the retained CPU source by its token. The worker refuses the request if that session has been replaced since, so a pair can never reach another photo. A photo opened with numeric or As Shot WB whose intent later becomes name-only Auto without a stored pair (a variant selection, a history restore) asks the same way from the canvas adjustment effect; `ImportedWbRequests` sends at most one request per worker session, so later asks join it and a failed estimate is not repeated on every edit. The pair is stored per asset (`ImportedAutoPairs`) and lands on the render and display model only; the sidecar stays name-only. Any model that still carries the intent, from Undo, a sidecar restore, a persisted merge or the Before/After baseline, takes the stored pair, and a pair landing inside an open edit transaction is not recorded as an edit. The live canvas, the scalar fast path, native detail and the eyedroppers render the pair as numbers, so nothing estimates twice.

Final outputs never depend on that request. A persisted preview with the pair renders it as numbers; without the pair, the preview and hosted sidecar thumbnails render one-shot (`decode(..., retainSource = false)`), so the core resolves the estimate. The retained CPU source would render the intent As Shot. Exports always resolve in the core.

The estimate is a synchronous wasm call on the render worker, so it never runs under an edit (#5923). `ImportedWbRequests` sends it only after the editor has posted nothing to the worker for `IMPORTED_WB_IDLE_MS` (400 ms, past the refine pass that follows a slider's last tick). Before any other request reaches the worker, `RawPipelineService` stores 1 into one byte of the worker's shared wasm memory (`imported_wb_cancel_flag`, handed to the main thread in the worker's `status` message). The estimate checks that byte once per row of its full-resolution passes and between the later ones, answers `resolve-imported-wb-cancelled` and keeps nothing; the request goes out again at the next idle moment while the photo's session is still open. So a slider tick never waits for the estimate, and the pair lands once, after the photographer stops: the first frame shows As Shot and shifts once to the estimate, the accepted cost of a fast cold open. Sharing the byte needs a cross-origin-isolated page, which every Maple deployment is (see the COOP/COEP note below). Without isolation the estimate still waits for an idle editor, but a request posted while it runs waits for it. `bun run e2e:imported-auto-wb-cancel` (local, needs WebGPU and the gitignored RAW fixtures; `MAPLE_IMPORTED_WB_FIXTURES` and `MAPLE_IMPORTED_WB_REPEATS` pick the files and trials) times live renders issued while the estimate runs, against the uninterrupted estimate, through the production service and worker in Chrome, once on a cross-origin-isolated page and once on a page without COOP/COEP.

### Bitmap-mask raster registry

A `bitmap` local-adjustment mask (`LocalMask` kind `'bitmap'`, `local-adjustment.ts` — the person/skin selection the Apple app derives from Vision, #3271) stores only its recipe in the sidecar; the raster itself is registered with the worker's WASM instance once and referenced by id. `register-mask-raster` (`raw-pipeline.mask-raster.types.ts`, `RawPipelineService.registerMaskRaster`) transfers an R8 raster (`width * height` bytes, 0 = weight 0, 255 = weight 1) under its 16-hex-char recipe digest and resolves with the raster id; `release-mask-raster` forgets it. On the wasm side (`raw-wasm/src/mask_registry.rs`, the mirror of raw-ffi's `maple_mask_raster_register`) every entry that parses a sidecar — the live session, the one-shot CPU and GPU decodes, the scene-linear entries, native detail, export — resolves each `bitmap` layer's digest against that one table before rendering, so a registered raster applies on every path, and the GPU chain binds it as the mask pass's mask plane. A digest nobody registered renders that layer at weight 0 (never a silent whole-image correction); the rest of the sidecar still loads. The registry is per WASM instance: a restarted worker needs its rasters re-registered. Nothing on the web _produces_ a raster yet — the mask overlay treats a `bitmap` layer as unresolved (no handles, tint weight 0) and lists it read-only in the mask panel; choosing the web segmentation source (server-side via the API's `describe` stack, or an in-browser model) is #3300's remaining slice.

The other two workers are `embedded-preview.worker.ts` (pulls the camera's embedded JPEG out of a RAW) and `addressing/maple-id-fallback.worker.ts` (content hashing for Maple IDs).

## WASM build and sync

The generated glue at `projects/maple-editor/src/lib/raw-pipeline/pkg/` is **gitignored**. Every `*.worker.ts` imports it statically, so `ng serve`, `ng build` and `ng test` all fail with `Could not resolve "./pkg/raw_wasm"` until it exists. Build it from this checkout's own Rust source — never copy a `pkg/` from another worktree, since one built at a different revision can be missing exports the current code imports.

```bash
cd src/raw-pipeline/raw-wasm && bash build.sh
cd ../../web && bash scripts/sync-raw-wasm.sh
```

`build.sh` runs `wasm-pack build --target web --release --features gpu,parallel -Z build-std=panic_abort,std` on the nightly toolchain pinned in `raw-wasm/rust-toolchain.toml`. Both features go into **one** bundle: `gpu` supplies the wgpu/WGSL entries, `parallel` supplies wasm-bindgen-rayon. A plain `wasm-pack build` is not equivalent. The script keeps a `pkg/.build-stamp` and no-ops in well under a second when no Rust source has changed (`--force` or `FORCE_WASM_REBUILD=1` overrides). In `src/web`, `npm run raw-wasm` chains build + sync, and the `prestart` / `prebuild` hooks run it automatically — but there is **no** `pretest` hook, so run it by hand before a test-only session.

`scripts/sync-raw-wasm.sh` copies `pkg/` into `maple-editor` and then patches wasm-bindgen-rayon's `workerHelpers.js`. Upstream spawns its thread-pool workers with a relative `new Worker(new URL('./workerHelpers.js', import.meta.url))`. esbuild folds that file into the render-worker chunk and does not rewrite a nested worker's spawn URL, so the worker cannot be served from the chunk-relative URL. The patch splits the file: the parent half keeps `startWorkers` and resolves the hash-free `pkg/workerHelpers.worker.js` from the app base, and that separate worker-side entry imports the glue at runtime. Both files are published by the `assets` globs in `angular.json`. The script aborts with a loud error if any of the upstream markers it depends on disappears, so a wasm-bindgen-rayon upgrade can't quietly reland the single-threaded fallback. Because `pkg/` is regenerated on every sync, the patch has to live in the script rather than in a committed edit.

### Cross-origin isolation and threading

Rayon needs `SharedArrayBuffer`, which browsers only allow in a cross-origin-isolated document. That requires `Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy: require-corp` on the document and the WASM fetch. They are set in three places: `architect.serve.options.headers` in `angular.json` (both dev servers), the API's `src/api/src/middleware/security-headers.ts` for Self Hosted, and `projects/maple-syrup/public/_headers` for Hosted (which also carries a least-privilege CSP, `nosniff`, `Referrer-Policy: no-referrer`, and a permissions policy disabling camera, microphone, geolocation, sensors, payment and USB).

`raw-wasm-init.ts` and `threading-runtime-policy.ts` then decide whether to start the pool. Threading requires cross-origin isolation _and_ a bundle exporting `initThreadPool`. On Chromium/V8 it additionally requires the `prepare_threaded_heap` pre-grow guard: V8 propagates shared-memory growth to other isolates asynchronously, so a parked Rayon worker can resume on a stale bound and trap during a decode. The guard grows the shared heap once, before any worker isolate exists. If the reservation can't be satisfied within the linked 4 GiB ceiling, threading stays off rather than risking the race. Non-Chromium engines were never subject to it and thread without the guard. Everywhere else — Safari, Firefox, or any host missing the headers — the pipeline runs single-threaded: slower on large RAWs, functionally identical. WebGPU is unaffected by all of this.

## Offline: service worker and IndexedDB

The app registers `ngsw-worker.js` with `registerWhenStable:30000`, disabled in dev mode. `ngsw-config.hosted.json` has four asset groups — the app shell (prefetch), the WASM (`/pkg/raw_wasm_bg.wasm`, lazy but prefetched on update), fonts, and images. It has no data groups: Hosted calls no server API. The 100 film LUTs (`resources/film-luts/*.mlut`) are copied into the build by the app's asset globs. `AppUpdateService` (`lib/sw/`) watches for a freshly downloaded version, toasts the user, and hard-navigates onto the new build at the next route change.

IndexedDB is used through one small in-house helper, `lib/util/idb.ts` (`openDb` / `reqToPromise` / `txDone`), by: the sidecar cache (`xmp/sidecar-idb-cache.ts`), the film-LUT cache (`film/film-lut-idb-cache.ts`), the observability config cache, the folder-listing cache (`state/folder-listing-cache.ts`), Maple-ID and library-slug registries (`addressing/`), user presets (`editor/presets/user-preset-store.ts`), and three folder-access backends that persist `FileSystemHandle`s so a Hosted user's folder survives a reload. See [caching](caching.md).

## API client and auth

The HTTP client and passkey auth for the Self Hosted client live in Just Maple. Hosted provides no interceptor and uses no auth service at all.

## Build and test

```bash
cd src/web
bun install

bun run start:syrup      # Hosted at http://localhost:4200
bun run build:syrup      # → dist/maple-syrup/browser/
```

Unit tests run on vitest through Angular's `@angular/build:unit-test` builder. There are 181 spec files in `maple-ui`, 402 in `maple-editor` and 9 in `maple-syrup` — so **`ng test maple-syrup` does not run the library suites**, and CI runs each project on its own. Pass the project name explicitly:

```bash
bun run test maple-ui       # the design system
bun run test maple-editor   # the editor library (note the capital M — it's the angular.json project name)
bun run test maple-syrup    # the Hosted app
```

End-to-end tests use Playwright, in two configs. `playwright.config.ts` runs `e2e/*.spec.ts` against a live `ng serve maple-syrup` on Chromium only — the decode path needs the cross-origin-isolation headers the dev server sets. `playwright.production.config.ts` runs `e2e/production/**` against _built_ artifacts in real installed Google Chrome, with the `chrome-hosted` project on port 4400 served by `scripts/serve-production-e2e.ts` or, for the artifact-only subset, by `serve-hosted-update-e2e.ts` and `serve-dist-coep.mjs`.

```bash
bun run e2e                          # dev-server suite
bun run e2e:production                # the Hosted production project
bun run e2e:production-artifacts      # brand assets, service worker, SW update, welcome intake
```

Storybook is wired against the `maple-syrup` project (`.storybook/main.ts`, `bun run storybook` on port 6006, `bun run build-storybook`); it picks up stories from `projects/**/*.stories.ts` in any project and maps `maple-editor`'s assets so bundled fonts resolve.

## Gates

| Command                                  | What it enforces                                                                                                                                                                                                                                                                                |
| ---------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `bun run format:check`                   | Prettier over exactly the files the branch changes vs `origin/main`, using the repo-pinned binary and `src/web/.prettierrc` — the same list and command as CI's `format-check` job. `--write` (`bun run format`) fixes instead. There is no lint step for web; Prettier is the only style gate. |
| `bun run check:hosted-artifact`          | The built Hosted bundle carries the expected icons, local fonts and WASM assets, the security headers in `_headers` match `scripts/hosted-security-header-contract.ts` exactly, and the app shell stays under 8 MB.                                                                             |
| `bun run check:hosted-capabilities`      | No server-only marker (route strings, Self-Hosted-only component selectors, UI labels) appears in any Hosted chunk; guarded source files don't reference forbidden symbols; and `main-*.js` stays under an 840 KB ratchet.                                                                      |
| `bun run maple-ui:adoption-check`        | A raw `<button>` or a `btn-primary`/`btn-ghost` class can't re-enter a directory already migrated to the Maple UI components.                                                                                                                                                                   |
| `bun run brand:check` / `maple-ui:check` | The synced brand assets and component-contract copies match their sources.                                                                                                                                                                                                                      |

`angular.json` also sets production budgets: 3 MB warning / 8 MB error on the initial bundle, 8 kB / 16 kB per component stylesheet.

CI (`.github/workflows/web.yml`) runs three jobs on every push and PR with no path filter: `web-build` (builds `maple-syrup`, then the four artifact/boundary/adoption checks and the production-artifact Playwright subset in installed Chrome), `web-test` (`ng test maple-syrup`), and `web-test-common` (`ng test maple-editor`). All three provision nightly Rust plus wasm-pack and build the WASM first, sharing one cargo cache key. Repo-wide gates in `.github/workflows/cross.yml` that also bite here: `format-check`, `file-budget` (400 soft / 600 hard LOC per file), `budget-headroom`, `codegen-drift`, `maple-ui-contracts`, and `fallow-audit-web` (dead code, complexity and duplication over changed files). More in [testing](testing.md).

## Deployment

**Hosted** deploys from `.github/workflows/deploy-hosted.yml` on every push to `main` that touches `src/web/**` or `src/raw-pipeline/**`. The job builds the WASM, runs `bun run build:syrup`, re-runs the artifact and capability checks, then `az storage blob upload-batch`es `dist/maple-syrup/browser` into a container on the `hornbeam` storage account. Uploads overwrite but never delete, so a client mid-session can still fetch chunks of the build it loaded. Only JS and CSS carry a content hash, so the batch is _not_ stamped immutable — `raw_wasm_bg.wasm`, `pkg/*.js` and `assets/**` keep stable names, and pinning them would strand clients on a stale binary. `index.html` and `ngsw*` are re-uploaded with `Cache-Control: no-cache`, because a cached copy of either would strand returning clients on the previous deploy. Deploys never cancel in progress.

Two things the workflow can't do: the container must be configured for SPA fallback (unknown paths → `index.html`, HTTP 200), and `_headers` is a Cloudflare Pages / Netlify convention that Azure Blob ignores — the COOP/COEP, CSP and other headers have to be applied by a transform rule at the public edge. `src/web/DEPLOY.md` covers the per-host static-hosting recipes (Cloudflare Pages, Netlify, Vercel, Apache, nginx), including the SPA fallback rule, the `application/wasm` MIME requirement, and the same no-cache rule for `index.html` and `ngsw.json`.
