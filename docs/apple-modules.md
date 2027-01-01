# Apple modules

The Apple app is built from Swift modules that another app can import. Maple's own app target is one consumer of them: it holds the app entry, the app shell, navigation and the settings screen, and nothing a second app would need to copy.

This page says which modules exist, what each may import, and the least code another app needs to present the editor and the library. The code below is taken from `src/apple/Packages/MapleConsumerCheck`, a stand-in for a second app that CI compiles, so it cannot drift from what the modules really offer.

## The modules

Four local packages under `src/apple/Packages`, in the order they depend on each other.

**The core, `MapleCore`.** No UI.

| Module                                                     | Holds                                                                                                                | May import                                        |
| ---------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------- |
| `MapleEditModel`                                           | The adjustment model, tools and their ranges, generated constants                                                    | nothing of ours                                   |
| `MapleFormats`                                             | Assets, sidecars and XMP, file formats, sidecar paths                                                                | `MapleEditModel`                                  |
| `MapleRender`                                              | The edit session, editor state, the render pipeline and its caches                                                   | `MapleEditModel`, `MapleFormats`                  |
| `MapleSources`                                             | The image-source protocol and file operations                                                                        | the three above                                   |
| `MapleSourceSMB`, `MapleSourcePhotos`, `MapleSourceImmich` | One module per backend                                                                                               | the four above                                    |
| `MapleLibrary`                                             | The library without its views: the browse and batch view models, grid filters, saved folders and last-source restore | `MapleRender`, `MapleSources`, the three backends |
| `MapleCore`                                                | The umbrella: re-exports every module above and holds the agent bridge                                               | all of them                                       |

**The design system, `MapleUI`.** Components that take plain values and closures and know nothing of the core. One module per tier (`MapleUIAtoms`, `MapleUIMolecules`, `MapleUITemplates`, `MapleUIOrganisms`, `MapleUIPages`), each importing only earlier tiers, and the `MapleUI` umbrella over them. It may not import the core or any view module.

**The view modules, package `MapleEditorUI`.** The app's own views, bound to the core.

| Module           | Holds                                                                                                              | May import                                                            |
| ---------------- | ------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------- |
| `MapleTheme`     | The app's SwiftUI tokens                                                                                           | `MapleEditModel`                                                      |
| `MapleCanvasUI`  | The image canvas and what the editor and library both show around it                                               | `MapleTheme`, `MapleUI`, `MapleRender`, `MapleSourcePhotos`           |
| `MapleEditorUI`  | The editor: the editor screen and every view it is built from                                                      | `MapleTheme`, `MapleCanvasUI`, `MapleUI`, `MapleRender`               |
| `MapleLibraryUI` | The library: sources tree, browse grid, detail and info panel, preview, batch and file-operation sheets, export UI | `MapleTheme`, `MapleCanvasUI`, `MapleUI`, `MapleLibrary`              |
| `MapleDroneUI`   | The drone import's screen, over the folder it copies into                                                          | `MapleTheme`, `MapleLibraryUI`, `MapleUI`, `MapleLibrary`, `MapleDJI` |

**The drone engine, `MapleDJI`.** Finds a drone, joins its Wi-Fi and copies its originals into a folder it is given. It imports nothing of ours and has no UI. iPhone and iPad only.

Rules that hold across all of them, each enforced by `tools/check_module_layers.py`:

- The core imports no UI framework and none of the view modules.
- The design system imports neither the core nor the view modules.
- The view modules do not import the app, and each imports only the view modules beneath it. `MapleEditorUI` and `MapleLibraryUI` do not import each other. Of them only `MapleDroneUI` imports `MapleDJI`, so an app that offers no drone import links neither Bluetooth nor Wi-Fi joining.
- No shared module holds an app shell or a navigation container. Screens differ between apps because navigation does, so a module offers a screen's parts and the app arranges and navigates between them. A sheet that carries its own title bar is the listed exception.

`tools/check_app_target_views.py` keeps new SwiftUI views out of Maple's app target, so new screens' parts land in a module where a second app can reach them.

## Presenting the editor from another app

Depend on the `MapleEditorUI` product (and `MapleRender` for the session types). The editor screen on one file is `EditorSessionHost`. It builds and keeps the editor's state for the open photo; the app says what closing means.

```swift
import MapleEditorUI
import MapleRender
import SwiftUI

public struct SecondAppEditor<ExportPanel: View>: View {
  @State private var session: EditSession
  let onClose: () -> Void
  let exportPanel: (EditSession) -> ExportPanel

  public init(
    fileURL: URL, onClose: @escaping () -> Void,
    @ViewBuilder exportPanel: @escaping (EditSession) -> ExportPanel
  ) {
    _session = State(initialValue: EditSession(asset: AssetRef(url: fileURL)))
    self.onClose = onClose
    self.exportPanel = exportPanel
  }

  public var body: some View {
    EditorSessionHost(session: session, onDismiss: onClose)
      .environment(\.editorExportPanel) { session in AnyView(exportPanel(session)) }
  }
}
```

What the app hands in:

- **The session.** `EditSession(asset:)` on an `AssetRef(url:)` for a file on disk. Edits go to the XMP sidecar beside the file; the original is never written.
- **Closing.** `onDismiss`.
- **The export panel** the editor presents when the photographer asks to export, through the `\.editorExportPanel` environment value. Leave it unset and the editor presents nothing.
- **Optionally**, `filmstripAssets` and `onSelectAsset` for a filmstrip of sibling photos, `onInfo` for an info button, and `onSessionActive` / `onSessionInactive` for an app that tells something else which photo is open.

An app that owns the editor's state itself uses the view directly: `EditorView(state: EditorState(session: session), onDismiss:onInfo:)`, keeping the `EditorState` for as long as the editor is on screen.

## Presenting the library from another app

Depend on the `MapleLibraryUI` and `MapleLibrary` products. Neither needs the `MapleCore` umbrella, so the agent bridge stays out of a second app. The parts are separate views; the app lays them out and navigates between them.

```swift
import MapleLibrary
import MapleLibraryUI
import SwiftUI

public struct SecondAppLibrary: View {
  @State private var browse = BrowseViewModel()
  @State private var selection: LibrarySelection = .none
  @State private var sessions: [AssetRef.ID: EditSession] = [:]
  @State private var sessionBuffer = BrowseSessionBuffer<AssetRef.ID, EditSession>()
  @State private var previewing: AssetRef?
  let onEdit: (AssetRef) -> Void

  public var body: some View {
    HStack(spacing: 0) {
      sourcesTree.frame(width: 260)
      BrowseGrid(
        vm: browse, sessions: $sessions, sessionBuffer: sessionBuffer,
        onOpenEditor: { previewing = $0 })
      DetailPanel(session: browse.selectedID.flatMap { sessions[$0] }).frame(width: 300)
    }
    .overlay {
      if let asset = previewing {
        PreviewView(
          asset: asset, assets: browse.assets, source: browse.currentSource, sessions: $sessions,
          onDismiss: { previewing = nil }, onEdit: onEdit, onSelectAsset: { previewing = $0 })
      }
    }
  }
}
```

- **`BrowseViewModel`** owns the open folder or source, its assets and the selection. `loadFolder` opens a folder.
- **`LibrarySidebar`** is the sources tree. It takes the selection and one callback per action (add, pick, rename, trash, connect); the app does the work in each. Twelve are required, which is a lot for a small app, and none has a default.
- **`BrowseGrid`** is the grid. It reports an open through `onOpenEditor`.
- **`DetailPanel`** shows the info panel for a session, or its empty state for none.
- **`PreviewView`** is the fast full-size preview with its pager and filmstrip.

### Adding the app's own views to the library

The library views are Maple's, and a second app cannot edit them. What it adds goes through `LibraryHostSlots`, an environment value (`\.libraryHostSlots`) with six optional slots. Each is `nil` by default, and a `nil` slot leaves the view as Maple draws it; Maple's own app sets none.

```swift
library.environment(
  \.libraryHostSlots,
  LibraryHostSlots(
    folderHeader: { folder in AnyView(NotesHeader(folder: folder)) },
    hidesSubfolders: { _ in browse.assets.isEmpty },
    gridContainer: { grid in AnyView(HStack { grid; NoteCards() }) },
    onOpenAsset: { asset in openCard(for: asset) },
    selectedFolderAccessory: { folder, depth in AnyView(PagesList(folder: folder, depth: depth)) }))
```

- **`folderHeader`** is drawn above the grid's content while a local folder is on screen, in `BrowseGrid` and in the phone's `LibraryGrid`. With a header, a local folder with no photos and no folders shows the header, not the empty state. Maple's own strip of sub-folders still follows it, unless the next slot says otherwise. The experimental Rust grid draws it too, inside its own scroller, so it scrolls with the photos; it is handed the environment around the grid and may change height at any time.
- **`hidesSubfolders`** is asked for the local folder on screen. Returning `true` leaves out the grid's own strip of sub-folders, for an app that draws them itself in its header (covers for a folder that holds only folders, say).
- **`gridContainer`** wraps the whole grid, so the app can put a panel beside or over it.
- **`onOpenAsset`** is asked on a photo tap before the grid opens it. Returning `true` means the app handled the tap. The photo is selected either way.
- **`selectedFolderAccessory`** is drawn under the selected folder's row in the sources tree, given the folder and the row's depth.
- **`sourceSections`** draws the app's own sections of the sources tree, after Maple's, and is given the tree's selection binding. See "The app's own rows in the sources tree" below.
- **`infoAccessory`** is drawn at the end of the Info pane, given the photo the pane shows: the place for what only the app knows about that photo. Maple's own presentations of the pane (the inspector, the sheet and the popover over a preview) carry the slots across for it.

`BrowseViewModel.currentFolderURL` says which local folder is on screen: it is set when `loadFolder(url:)` starts listing a folder and is nil for every other source, as soon as any other load begins, and when the listing fails. So a header never stands in for a load error: the grid's own error and Retry show instead. It is observed, so a view that reads it follows the folder.

Like the library's other environment hooks, the slots do not cross a `.sheet` or `.popover`; set them again on content presented that way.

## A library that is not on this device

Maple's core knows local folders, Photos and SMB shares by name. Any other library, such as an app's own server, plugs in through seams that carry the app's values without Maple reading them. Each one defaults to what a local folder does, so Maple's own behaviour does not depend on them. This section grows as the seams land (#6350).

### An asset's host reference, and where it was listed from

An app's source is an `ImageSource`. Two members of that protocol, both optional to implement, say what the assets it lists carry:

```swift
public actor MyServerSource: ImageSource {
  public nonisolated var listedProvenance: AssetRef.ThumbnailProvenance? {
    .remote(origin: account)
  }

  public nonisolated func hostReference(for ref: ImageRef) -> (any Hashable & Sendable)? {
    MyAssetReference(account: account, serverID: ref.id)
  }
  // images(), thumb(for:), preview(for:), rawBytes(for:), writeXMP(_:for:)
}
```

- **`AssetRef.hostReference`** is the app's own value for finding the asset again: any `Hashable & Sendable` type. `BrowseViewModel` asks the source for it when it lists an asset, and every copy of the asset keeps it, including a copy with other bytes and a rename. The app reads it back with a cast (`asset.hostReference as? MyAssetReference`). Maple never looks inside it. Two assets are equal only if their references are too.
- **`AssetRef.ThumbnailProvenance.remote(origin:)`** marks an asset a remote service listed. `origin` is the app's key for one server or account. `nil`, the default, leaves the asset to be resolved from its file URL.

A remote asset's thumbnail is cached under `AssetRef.sourcelessThumbnailKey`, which is its `stableID` and nothing else. The origin is not part of the key, so a source must list ids that are unique across the servers it can reach.

### A folder level the app lists itself

`BrowseViewModel.loadSource(_:)` lists a flat source through `images()`. A source with folders, or one whose listing carries more than `ImageRef` holds (stacked pairs, capture dates, its own writers), lists a level itself and hands the result over:

```swift
await browse.loadHostListing(from: mySource) {
  let level = try await mySource.list(path)
  return .init(assets: level.photos.map(mySource.asset), subfolders: level.folders)
}
```

- The grid shows the assets and the folders, and `currentSource` becomes the source, so thumbnails and rename go through it.
- The newest load wins: a listing that finishes after a later load began is dropped.
- A thrown error becomes `loadError`, and the grid's Retry runs the same listing again.
- A load that has to wait before it can start (for a sign-in, say) takes a ticket first, `browse.beginNavigation()`, and starts only if `browse.isCurrent(ticket)` still holds afterwards: no later navigation has begun and no other load has started on that grid. So a folder the person picked during the wait is not replaced. A cancelled load leaves the grid as it was, whether its listing threw or answered anyway.
- Check `isCurrent(ticket)` on the main actor and start the load in the same step, with no `await` between the check and the call. `loadHostListing` claims the grid before it first suspends, so `guard browse.isCurrent(ticket) else { return }` followed directly by `await browse.loadHostListing(…)` is safe; anything awaited in between is a gap in which another navigation can begin.
- A navigation that gives up instead of loading calls `browse.finishAbandonedLoad(ticket)`. It ends the loading state only while the ticket is still current, so it never ends the loading state of a later navigation or load.

### When a remote thumbnail changes, and how fast to ask

Two more optional members of `ImageSource` cover what only a remote source knows:

```swift
public nonisolated func thumbnailChangeToken(for ref: ImageRef) -> String? {
  listedStamps[ref.id]  // the server's own stamp from the latest listing
}

public nonisolated var thumbnailsWaitOnNetwork: Bool { true }
```

- **`thumbnailChangeToken(for:)`** returns a value from the source's latest listing that changes when the source's own copy of that thumbnail changes: a thumbhash, or a stamp the server keeps. The loader keeps the token beside each cached thumbnail. When the source later reports a different one, that thumbnail alone is a cache miss and is fetched again. `nil`, the default, means the source never says, and the cached thumbnail is always used.
- **`thumbnailsWaitOnNetwork`** is `true` for a source whose thumbnails are small network reads. Up to 16 of its fetches run at once instead of queueing behind the decode gate, and a tile that got nothing keeps asking (after 2, 6 and 15 seconds, then every 30) for as long as it is on screen. `false`, the default, keeps today's behaviour.

The token is not a version number, and this is not a way to version thumbnails:

1. It comes from the source. It must never be derived from a pipeline, app or build version.
2. It is kept beside the cache entry (a small stamp file and an in-memory map). It never enters a file name or a cache key, so the same key reads the thumbnail with or without a token.
3. Local folders, SMB shares and Photos return `nil`. Their thumbnails stay fresh from the original's and the sidecar's modification times, as before.

A cached thumbnail with no token beside it (cached before its source had tokens) is taken as current and given the first token it is read under.

Maple's Immich source is built this way. Its assets carry `.remote(origin:)` with the server's address and an `ImmichAssetReference`, and the places that act on an Immich photo read `asset.immichServer`. Its change token is the photo's thumbhash, which Immich changes when it renders a thumbnail again. It leaves `thumbnailsWaitOnNetwork` at `false`.

### The app's own rows in the sources tree

`LibraryHostSlots.sourceSections` draws the app's sections after Maple's own (folders, Photos, connections). The sources tree has one selected row across all of it, held in `LibrarySelection`. A row of the app's is selected with `.host`, carrying any `Hashable` value of the app's:

```swift
sourceSections: { selection in
  AnyView(
    ForEach(myFolders) { folder in
      Button(folder.name) {
        selection.wrappedValue = .host(folder.id)
        open(folder)
      }
      .fontWeight(selection.wrappedValue == .host(folder.id) ? .bold : .regular)
      .sourcesTreeRow(id: "mine:\(folder.id)", isSelected: selection.wrappedValue == .host(folder.id))
    })
}
```

`sourcesTreeRow(id:isSelected:)` is how a row of the app's stays in view: while it is the selected row the tree scrolls to it, when it becomes selected and when the iPhone drawer opens, as it does for Maple's own folder rows. The id must be unique in the tree.

`assetOrFileDropDestination(isTargeted:assets:files:)` makes a row a drop target the way Maple's own folder rows are: photos dragged from the grid arrive as their ids, files dragged in from outside as URLs. Each handler returns whether it took the drop, and `false` fails it, so a row that cannot take photos says so. A drag from the grid carries the photos' file URLs as well; those go nowhere, even when `assets` returns `false`, because they are the same photos. A handler that returns nothing still compiles and counts as taking the photos.

Setting the binding to `.host` takes the highlight off Maple's rows, and picking one of Maple's rows takes it off the app's. Maple compares the value and never reads it. Maple's own Immich rows are `.host` rows carrying an `ImmichSavedSelection`.

### A badge on a grid tile

A grid tile is a `PhotoGridItem`, which an app can build from plain values: an id, a display name, a `ThumbnailSource` and its overlays. `GridCellOverlays.badge` is one optional badge for a state only the app knows (kept on the server only, waiting to upload):

```swift
PhotoGridItem(
  id: asset.sourcelessThumbnailKey, displayName: asset.displayName,
  thumbnailSource: .local(asset, source: ImageSourceBox(source)),
  overlays: GridCellOverlays(
    badge: GridCellBadge(icon: "cloud", accessibilityLabel: "Kept on the server only")))
```

`icon` is a name from the Maple UI icon registry. The badge is drawn in the tile's top-left corner with the Hidden and Live badges. A tile is one accessibility element, so the badge's label is spoken as part of the tile's own label, after its name (`PhotoGridItem.accessibilityLabel(multiSelectChecked:)`). It is part of the tile's equality, so a tile redraws when its badge changes. `nil`, the default, draws nothing.

### The grid itself, for the app's own screens

`BrowseGrid` is the folder grid, bound to a `BrowseViewModel`. An app with a screen of its own (a timeline, a search) draws with the grid underneath it:

```swift
PhotoGrid(
  data: results,
  columns: .fixed(4, spacing: 6),
  provider: ThumbnailProvider.local(),
  displayMode: .fit,
  onAppearItem: { if $0.id == results.last?.id { loadMore() } },
  onTap: { photo, _ in open(photo) },
  makeItem: { PhotoGridItem(id: $0.id, displayName: $0.name, thumbnailSource: …, overlays: …) })
```

- `data` is the app's own collection, of any `Identifiable` element. `makeItem` turns one element into a tile, and is called only for tiles on screen.
- `onTap`, `onAppearItem` and the rest hand the app's element back, so the app keeps no lookup from tile to element.
- `ColumnStrategy` is the column rule: `.fixed`, `.adaptive`, or `.responsiveBySizeClass` (Maple's own library layout).
- `dragPayload` and `contextMenuItems` are per element and off by default. On the Mac, `CopyPhotosMenuItem(identifier:assets:)` is Maple's "Copy" for a context menu.
- The grid does not scroll; put it in a `ScrollView`, with whatever headers the screen has around it.

### The browse header over a screen of the app's own

On the Mac and iPad the folder grid draws its own head (the title, Filter, Select, More and what the folder holds) and, at the foot, a path line whose camera shows or hides the sidebar. Both come from the `BrowseHeaderModel` passed to `BrowseGrid`. On the iPad a screen of the app's own that replaces the grid (a timeline, a map) floats a header with the sidebar toggle, the title and Settings with `floatingBrowseHeader(_:)`:

```swift
MyMapView()
  .floatingBrowseHeader(
    BrowseHeaderModel(
      title: "Map", displayMode: nil, onBack: nil, isSidebarVisible: sidebarShown,
      onSearch: { openSearch() }, onSettings: { openSettings() },
      onToggleSidebar: { toggleSidebar() }))
```

- `displayMode` is the grid's fill or fit toggle; `nil` leaves it out, for a screen with no grid.
- `onSearch` adds a Search button for the app's own search; `nil`, the default, leaves it out.
- `onAddFolder` and `onNewFolder` add those rows to the folder grid's More menu; `nil`, the default, leaves them out.
- `showsPathLine: false` leaves the folder grid's path line out, for an app that shows where you are itself. The line's camera and Back button go with it, so that app offers its own, or draws `BrowsePathLine` under its whole window, sidebar included, as Maple does.
- `showsTitle: false` leaves the folder's name out of the head over the folder grid, for an app that names the folder itself. What the folder holds, the filter field, Select and More then share one short row. The floating header over a screen of the app's own keeps its title.
- The selection toggle belongs to the folder grid and is not shown here.
- It shows under the same conditions as the folder grid's head (regular width, not the phone layout) and hides the navigation bar while it does. On the Mac it does nothing.

### The path line under an open photo

`photoPathLine(_:)` on `PreviewView` or `EditorSessionHost` runs a path line along the photo's foot in place of the Close button: a camera and the photo's folders, then its name, and **Editor** while editing. Maple's own shells use it; an app that doesn't ask for it keeps Close.

```swift
EditorSessionHost(session: session, onDismiss: showPreview, onInfo: showInfo)
  .photoPathLine(
    PhotoPath(
      folders: browser.folderTrail, folderTitle: "Photos", photo: session.asset.displayName,
      onFolder: { folder in leave(to: folder) }, onPreview: { closer() }))
  .environment(\.editorCloser, closer)
```

- `onFolder` gets the folder pressed, or `nil` for the photo's own folder.
- `onPreview` is the editor's way back to Preview; leave it out on Preview itself.
- The photo fills the window beneath the line, in the same place in Preview and the editor, and the controls stand above it. Below 760 points the path starts at the photo's own folder.
- The line fades with the other controls while a slider is dragged and during a pull-down.

### Where an edited remote photo's preview is saved

While a photo is edited, Maple saves its developed display preview when the person pauses and when they leave the editor. For a local file that preview goes next to the RAW, like its sidecar. An asset with no local file has nowhere of Maple's to put it, so the app supplies the place:

```swift
EditSession(asset: asset, remoteSidecarStore: myStore, previewSink: MyPreviewUpload(asset))
```

`previewSink` is any `DisplayPreviewSink`: one method, `write(_:)`, handed the encoded AVIF. It is best effort and never throws, because a preview is a cache. A local file keeps its own sink whatever is passed, and with no sink the preview of a remote asset stays in memory only.

When the editor is left after the sink took a new preview of an asset without a file URL, Maple drops the thumbnail it cached for that asset and the grid tile and the Preview page ask the source again, whatever its change token says. So a source whose server renders the thumbnail from the uploaded preview shows the edit as soon as the editor closes. An asset whose sink took nothing in that session keeps its cached thumbnail. Only tiles of the same source reload: a photo another source lists under the same id is left alone.

Hosts must give the same photo the same `thumbnailProvenance` on every route that lists it (folder, timeline, search). A route that assigns a different provenance misses the refresh after an edit.

This reload happens once, when the editor closes, and it asks the source straight away. The sink has to meet one of two conditions for that request to get the new picture:

1. `write(_:)` returns only once the source's `thumb(for:)` for that photo answers with the new thumbnail (the upload is done and the server has rendered from it). The tile shows the edit as the editor closes.
2. Otherwise the source reports a new `thumbnailChangeToken(for:)` for the photo once its new thumbnail is ready. The token is read when a tile loads, so the edit shows the next time that tile loads (it comes back on screen, or the folder is listed again), not at once.

A sink that returns as soon as the upload is queued, from a source with no change token, can leave the old thumbnail cached for that photo until something else replaces it.

### A histogram before the photo's pixels arrive

Maple's histogram (`MiniHistogram`) is computed on this device from the frame the editor is showing, so a remote photo has none until its bytes have arrived and a first frame is up. A source that keeps a histogram of each photo can fill the gap:

```swift
.environment(\.initialHistogram) { asset in
  try await myServer.histogram(of: asset)
}
```

It is asked only while the editor has presented no frame for the photo, and what it answers is shown until the on-device histogram replaces it. Answering `nil` leaves the placeholder. Maple's own presentations of the Info pane over a preview carry the value across, like the host slots.

### A panorama stitched somewhere else

The merge sheet runs whatever `PanoStitching` its `PanoMergeSession` was built with, so an app passes its own: `PanoMergeSession(stitcher: MyServerStitcher())`. A stitcher that does not run in this process says so through three members, all `true` by default:

- **`runsInDeviceMemory`**: `false` means the stitch is not sized to this device's memory, is not refused when the frames would not fit it, and is left running when the system warns that memory is low. A matcher fallback is then reported without naming this device, and without the link to this device's Settings.
- **`supportsEdges`**: `false` hides the sheet's Edges section, for a stitcher that does not apply Boundary Warp or Auto Crop.
- **`supportsSeamEditing`**: `false` hides Edit Seam Regions, and the session then accepts no seam regions, for a stitcher that cannot take them.

`PanoResult.hostResult` carries back whatever only the app knows about the result, such as where its server stored the panorama; Maple never reads it. `PanoMergeSession.use(_:)` switches a session to another stitcher, for an app that offers both: whatever is in flight stops, the alignment is dropped because one stitcher cannot reuse another's, and the same frames are previewed again.

### Renaming photos the source keeps

Maple renames files in local folders and on SMB shares itself. A source whose files live somewhere else renames them itself, and says it can by also conforming to `SourceFileOperations`:

```swift
extension MyServerSource: SourceFileOperations {
  public func previewRename(_ batch: SourceRenameBatch) async -> [BatchRenamePreviewItem] { … }
  public func rename(_ batch: SourceRenameBatch) async -> [BatchRenameApplyResult] { … }
}

let sheetModel = BatchRenameViewModel(assets: selection, renamingThrough: browse.currentSource)
```

- The source is handed the whole batch as the sheet describes it: the photos in selection order, the template, the sequence start and pad width, and the collision choice. It is not handed finished names, because a remote source usually renders them itself (it holds each photo's capture date) and applies its own collision rules.
- Each call answers one entry per photo: for the preview, the name it would take or why it cannot be renamed; for the rename, the name it took, or that it was skipped or failed, with the reason. One photo failing is its entry, never a thrown error for the batch.
- The sheet's model keeps the answer honest. Entries are matched to photos by id, so the list is always in selection order whatever order the source used. A photo the source did not answer for is shown as "no result", not dropped. A template that would change a file's extension is refused before the source is asked to rename.
- A source that does not conform is read-only for rename: `BatchRenameViewModel(assets:renamingThrough:)` then opens the sheet with its Rename button off and the reason on every row.

A RAW and its JPEG shown as one tile carry a `RawJpegStack` on the asset. For a pair in the app's own source, the JPEG's location is `.host(.init(myReference))`: the app's own `Hashable` value, which Maple compares and never reads. `stack.hostCompanion` hands it back, so the source can rename, move or trash the JPEG with its RAW.

Move, trash and folder operations are not on this protocol. Maple's own are carried out by its app shell, and a second app's are carried out by its own shell, so nothing in these packages would call them.

### Moving and trashing photos the source keeps

What the packages hold for move and trash is the vocabulary the shared sheets and pickers pass around. Each type has a `.host` case that carries the app's own `Hashable` value, so the app can use Maple's sheets for its own folders and get its value back to act on:

| Type                               | The `.host` case carries                                                                                    | Used by                                             |
| ---------------------------------- | ----------------------------------------------------------------------------------------------------------- | --------------------------------------------------- |
| `AssetDropDestination`             | the app's folder                                                                                            | a drop on the sources tree, "Move here"             |
| `FolderMovePrompt.Target`          | the app's folder                                                                                            | the "Move Folder to…" picker (`FolderMoveVM.begin`) |
| `TrashBrowserContext`              | the app's library, and the browser's title                                                                  | the in-app Trash browser (`assetTrashSheets`)       |
| `AssetTrashItemResult.Destination` | the words the report shows ("Moved to the server's trash")                                                  | the trash result report                             |
| `PhoneAssetMoveSource` (iOS)       | a `PhoneHostMoveSource`: the root path, the folders under a path, and the app's value for the picked folder | the phone's "Move to" picker                        |

The sheets hand the value back and never read it. Carrying out the move or the trash is the app's.

The Trash browser lists what the app loads into it. A row for an item in the app's own source is `TrashBrowserRow(id:displayName:trashedDate:size:originalRelativePath:)`, with whatever id the app needs to find the item again. Each row action answers a `TrashRowActionOutcome`; besides `.succeeded` and `.failed`, a source that needs them has `.kept(notice:)` (the trashed copy is gone but the photo is still in the library) and `.stale(reason:)` (the item was restored or purged elsewhere since the list loaded). Both take the row off the list and say why. Passing `onRestoreFolder` to `assetTrashSheets` groups the list by the folder each item was trashed from and gives each group a Restore Folder button; without it the list is flat, as it is for Maple's own sources.

`SelectionFileCapability.canRenameOrMove(_:from:)` is the one check behind the phone selection bar's Rename and Move buttons: local files and connected SMB photos can, Photos never can, and anything else can only when its source conforms to `SourceFileOperations`.

### Saving a remote photo's edits

An edit session saves through a sidecar store. A local file has Maple's own; an asset with no local file is given one by the app: `EditSession(asset:, remoteSidecarStore:)`. The store is an actor that conforms to `SidecarStoreProtocol`, and to as many of the refinements as it can honour:

- **`ReconcilingSidecarStoreProtocol`**, for a store that merges a save made from a stale document onto what is there now, instead of refusing it. It publishes each merge as a `ReconciledSidecar` through a `SidecarReconciliationHub`, and the editor adopts it and confirms.
- **`WorkflowSidecarStoreProtocol`**, for snapshots and history: it reads the document and publishes a `WorkflowPublication`. `WorkflowPublication.output(current:)` gives the document to store and `acknowledged(in:)` says whether a command already landed.
- **`WorkflowVariantSidecarStoreProtocol`**, for more than one version of a photo.

`WorkflowSidecarCore` is the shared engine these use, so every store merges and records history the same way: `reconcile`, `holdSameAdjustments`, `headId`, `variantWorkflow`, `checkpoint`, `commit`. A store reports a refusal with `WorkflowSidecarError(message:)`.

Three things every such store owes the document it replaces, each shown by `SecondAppSidecarStore` in the consumer check against real sidecar files:

- **Keep what the editor does not model.** A save serializes with the metadata and `XMPParser.parsePassthrough` of the document it replaces, and embeds that document's workflow record again, so snapshots, history and another app's fields outlive it.
- **Record a real edit.** `commitSemantic` appends a `WorkflowHistoryEntry` with `WorkflowSidecarCore.commit`: its parent is `headId` of the document, its checkpoint is `checkpoint` of what is being saved, its writer is `WorkflowContract.appleWriter`.
- **Merge a stale save.** When the stored document is no longer the one the editor read, and the two do not `holdSameAdjustments`, the save is `reconcile`d onto it and published through the hub.

A store that keeps what it read also implements `discardLoaded()`: after the host app itself writes a sidecar, as batch metadata does, the next load must read the document again. For a photo that is open at that moment, `readReplacement(showing:culling:)` hands the editor the document as it is now, and once the editor confirms it, later saves are based on it. A store without it stays correct: the editor keeps what it loaded, and its next save merges.

### Reopening the app's own source on the next launch

Maple saves the last source and reopens it on cold start. An app's source is saved as `SourceSelection.host(kind:payload:)`: `kind` names whose it is, and `payload` is JSON the app wrote. Maple stores the bytes and hands them back; it never reads them.

```swift
SourceSelectionStore.save(.host(kind: "my-server", payload: try JSONEncoder().encode(mySelection)))

SourceRestoreActions(
  openFolder: …, connectSMB: …,
  openHostSource: { kind, payload in
    guard kind == "my-server", let saved = MySelection(payload) else { return .unavailable }
    return .opening(open(saved))  // the task carrying the load, or nil
  },
  autoPickInitialSource: …)
```

- **`.opening(task)`**: the app is opening it. Maple waits for the task the way it waits for a folder or a share.
- **`.unavailable`**: no source of the app's can open it (a kind it does not know, a payload it cannot read, a server it no longer has). Maple forgets the selection and runs the launch fallback, exactly as for a folder whose bookmark is invalid. The next launch finds nothing saved, so it cannot loop.

On disk a selection is a JSON object with one key. Maple's own four cases (`filesystem`, `photoKit`, `photoKitFilter`, `smb`) keep the shape they have always had. Any other key is a host selection: the key is the kind and the value, byte for byte, is the payload. That is the shape an earlier build wrote for a source it knew by name, so the two read each other's: an Immich selection saved by an earlier build opens in this one, and one saved by this build opens in an earlier one. A kind may not be one of Maple's four names, and a payload must be JSON; a selection that breaks either is not saved.

Maple's Immich source saves `ImmichSavedSelection` under the kind `immich`.

## What the consumer check proves, and what it does not

`MapleConsumerCheck` is a separate package, so only `public` API is in reach, and it uses plain `import`, never `@testable`. It builds the two views above and a third that owns its own `EditorState`, fills all six library slots, and reads `currentFolderURL`; one test loads a folder and checks that property follows it. It also has a source of its own for a made-up server: a test lists it through `BrowseViewModel`, reads its own reference back from the asset and from a renamed copy, and checks the remote provenance and the thumbnail key. A second test gives a thumbnail a new change token and expects exactly one more fetch. A third saves a selection of its own source and expects its own opener to get the same bytes back on restore. It also draws its own section in the sources tree and selects a row of it, and hosts a grid of tiles built from values with a badge. One more opens an edit session on its own asset with its own preview sink and expects one encoded preview to be written to it. The last supplies a stitcher that runs elsewhere and returns a fixed result with its own value attached, and switches the session back to an on-device one. It keeps a photo's edits in a sidecar store of its own: a test saves from a stale document, and expects the merge of both devices' edits to be published and adopted; another checks a history action built on a changed document is refused. For rename, its source conforms to `SourceFileOperations`: tests rename three photos through the sheet's model with one name already taken, check the preview and the result agree and are in selection order, give a short and reordered answer and expect the gap filled, and check a source that does not conform leaves the sheet read-only. For move and trash, it builds each shared type with its own folder value, hosts the move picker and the trash sheets with it, and checks rename and move are offered for its source and not for a read-only one. Its tests host each one once in an off-screen window, on macOS and on the iPhone simulator, long enough for the editor to build its state and mount the real screen. No RAW is opened: the editor points at a file that does not exist and shows its empty canvas.

CI compiles the package on macOS in the Swift compile job (`apple.yml`). The hosting tests and the iPhone build run locally; CI's compile job has no linked core to run them against.

It does not prove that a second app's editor renders a photo correctly, that every callback of the sources tree is enough to build a working library, or anything about navigation, which is the app's own.
