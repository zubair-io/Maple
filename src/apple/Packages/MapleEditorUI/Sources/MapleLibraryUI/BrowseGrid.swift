// BrowseGrid.swift — Lazy thumbnail grid for the Browse column.
//
// Mac/iPad: column in NavigationSplitView. iPhone: each folder level.
// Supports selection, keyboard culling (stars 1-5, P/X flags, arrow nav).
//
// M1b (#1490): migrated onto the shared PhotoGrid / PhotoThumbnailCell /
// ThumbnailProvider. The inline LazyVGrid / ForEach body is replaced; ErrorBanner / keyboard shortcuts are kept unchanged.
//
// #3099: sub-folders render as a `FolderTileSection` of shared `FolderTile`s
// ABOVE the photo grid (the Windows `BrowseFolderTiles` design), replacing
// the 3:2 `FolderCell` that used to flow inline through `PhotoGrid`'s
// `leading:` slot.
//
// #2924: `BrowseEmptyState` moved to its own file so the iPhone's
// `LibraryGrid` can render the same overlay — it was `private` here, and
// phone consequently had no empty state at all.

import MapleCanvasUI
import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI
import os

let browseGridLogger = Logger(subsystem: "app.justmaple.aperture", category: "browse-grid")

#if os(macOS)
  import AppKit
#endif

// MARK: - GridDisplayMode
// Moved to MapleLibraryUI/ThumbnailImage.swift (#1490 M0).

// MARK: - BrowseGrid View

public struct BrowseGrid: View {
  /// Injected from `AppShell`. `BrowseViewModel` is `@Observable`, so we
  /// receive the instance directly — no observed-object wrapper needed.
  let vm: BrowseViewModel
  @Binding var sessions: [AssetRef.ID: EditSession]
  let sessionBuffer: BrowseSessionBuffer<AssetRef.ID, EditSession>
  /// How image cells render their thumbnails. Owned by the parent shell so
  /// the toolbar toggle survives BrowseGrid view re-creation. Defaults to
  /// `.fill` when the parent doesn't pass a binding.
  var displayMode: Binding<GridDisplayMode>? = nil
  /// Fired by the empty state's "Grant Access" button when
  /// `vm.photosAuthNeeded` is true. `nil` in previews / non-Photos flows.
  var onGrantPhotosAccess: (() -> Void)? = nil
  /// Single-click on a sub-folder cell. Shell navigates the explorer into
  /// that folder (claims security scope + reloads the grid).
  var onNavigateFolder: ((URL) -> Void)? = nil
  /// Security-scope bookmark of the currently-browsed local folder — the
  /// ancestor every sub-folder tile in `vm.subfolders` is a CHILD of.
  /// Threaded straight from `AppShell`'s `currentRootBookmark`, the same
  /// value the sidebar's `FolderTreeRow` re-claims scope from at any
  /// depth (#2779). `vm.subfolders` is only ever populated by local
  /// filesystem browsing (`BrowseViewModel.loadFolder`) — PhotoKit and SMB
  /// sources never set it — so `nil` here (no local folder open)
  /// naturally also means no folder tiles are on screen to drop onto.
  var currentRootBookmark: Data? = nil
  /// Drop-onto-folder-tile (#2779). Same signature as
  /// `LibrarySidebar.onDropAssets` and routed by `AppShell` into the
  /// SAME `handleAssetDrop` entry point the sidebar's `FolderTreeRow`
  /// uses — not a forked copy — so eligibility rules (PhotoKit excluded,
  /// cross-source-kind rejected, same-folder-drop rejected as
  /// `FileOperationError.sameFile`) and the Option-to-copy / collision
  /// flow are identical between the two drop surfaces. `nil` disables
  /// drop-onto-tile entirely (e.g. previews).
  var onDropAssetsOnFolder: ((URL, Data, Set<AssetRef.ID>?, Bool) -> Void)? = nil
  /// Double-click on an image cell. Shell switches into Full-image / Edit
  /// mode with that asset as the active session.
  var onOpenEditor: ((AssetRef) -> Void)? = nil
  /// A cell scrolled into view; its session is staged in `sessionBuffer`, not `sessions` (#6130).
  var onPrimeVisibleCell: ((AssetRef) async -> Void)? = nil
  var onReadGridFilterMetadata:
    (@MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata)? = nil
  /// Fired when the user taps "Merge to Panorama…" from the selection bar
  /// (≥2 assets selected). `nil` suppresses the bar entirely (e.g. previews).
  var onMergePanorama: (() -> Void)? = nil
  /// Fired when the user taps "Edit Metadata…" from the selection bar.
  /// `nil` hides the button; the bar itself is still shown when `onMergePanorama` is set.
  var onEditMetadata: (() -> Void)? = nil
  /// Fired when the user taps "Batch Rename…" from the selection bar
  /// (#2641). `nil` hides the button.
  var onBatchRename: (() -> Void)? = nil
  /// macOS Export recipes for the checked selection (#5435). `nil` hides the button.
  var onExportRecipes: (() -> Void)? = nil
  /// Exports the checked photos, and moves them through a folder picker.
  var onExport: (([AssetRef]) -> Void)? = nil
  var onMove: (([AssetRef.ID]) -> Void)? = nil
  /// iPad: the floating one-row header that replaces the navigation bar (#5435).
  var header: BrowseHeaderModel? = nil
  var phone: BrowsePhoneHooks? = nil
  /// Delete key / "Move to Trash" context-menu item (#2653). Fires with
  /// the currently-active selection (multi-select checked set, or just
  /// the focused single asset). `nil` disables both the Delete-key
  /// shortcut and the per-cell context-menu item — e.g. previews.
  var onTrashAssets: (([AssetRef.ID]) -> Void)? = nil
  /// App-level copy/paste/sync-adjustments clipboard (#944). `nil` hides
  /// the selection bar's paste/sync buttons and disables the ⌘C/⌘V
  /// keyboard shortcuts (e.g. previews, where nothing is wired to write
  /// sidecars).
  var clipboard: AdjustmentClipboard? = nil

  /// Rename affordance (#2842). Read here (rather than only inside
  /// `GridCellRenameCaption`, which reads its own copy via inherited
  /// environment) because the context-menu closure below needs it too —
  /// `.contextMenu` content is built from a plain closure capture, not a
  /// `View` with its own `@Environment` access. `nil` in previews / flows
  /// that never inject the action (matches every other environment-action
  /// consumer in this file).
  @Environment(\.assetRename) var assetRename
  @Environment(\.batchAdjustmentLibrary) var batchLibrary
  @Environment(\.batchMetadataHost) var metadataHost
  @Environment(\.libraryHostSlots) var hostSlots
  #if os(iOS)
    @Environment(\.horizontalSizeClass) private var horizontalSizeClass
    @State var pinch = ColumnPinch()
    @AppStorage(ColumnPinch.storageKey) var storedColumns = LibraryGridZoom.defaultColumns
    private var isCompact: Bool { horizontalSizeClass != .regular }
  #else
    private let isCompact = false
  #endif

  /// Local fallback when no parent binding is supplied (e.g. previews).
  /// Real toolbar wiring lives on `AppShell`.
  @State private var localDisplayMode: GridDisplayMode = .fill
  /// The last plain-clicked tile anchors macOS Shift-click ranges. A stale
  /// anchor from another folder is ignored by `selectRange`.
  @State var selectionAnchorID: AssetRef.ID?
  /// More's Inspect: the Info pane beside the photos.
  @State var isInspecting = false
  @State var trashCandidates: [AssetRef.ID] = []

  /// Resolved mode — parent binding wins; otherwise the local @State.
  var resolvedDisplayMode: GridDisplayMode {
    displayMode?.wrappedValue ?? localDisplayMode
  }

  /// On iPhone the head is the only chrome. On iPad it replaces the
  /// navigation bar at regular width, and in a compact (collapsed split view)
  /// column too when the host's model says so.
  var activeHeader: BrowseHeaderModel? {
    header?.replacesNavigationBar(isCompact: isCompact) == true ? header : nil
  }

  private func inspector() -> BrowseInspector {
    BrowseInspector(
      asset: isInspecting ? vm.selectedAsset : nil,
      sessions: $sessions, sessionBuffer: sessionBuffer, onPrime: onPrimeVisibleCell)
  }

  /// The Show-row chips, where there is no head to hold the filter.
  @ViewBuilder
  private func filterBar(matchingCount: Int) -> some View {
    if !vm.assets.isEmpty, let onReadGridFilterMetadata {
      GridFilterBar(vm: vm, readMetadata: onReadGridFilterMetadata, matchingCount: matchingCount)
    }
  }

  /// True when the current folder has neither sub-folders nor images. The
  /// empty-state overlay only takes over in that case — otherwise we're
  /// browsing a populated folder.
  /// Only on the Mac title-row layout, once every photo's facts are read
  /// and none matched.
  private func queryHidesAll(_ visibleAssets: [AssetRef]) -> Bool {
    header != nil && visibleAssets.isEmpty && !vm.query.isEmpty
      && (!vm.assets.isEmpty || vm.offersSearchScope)
      && !vm.gridFilterLoading && vm.gridFilterError == nil
      && vm.gridFilterMetadata.count == vm.assets.count
  }

  private var showsFolderTiles: Bool {
    (!vm.isSelecting || isPhone) && !vm.subfolders.isEmpty && hostSlots.showsSubfolders(in: vm)
  }

  /// With folder tiles on screen the message sits under them, as the design
  /// draws it; otherwise it fills the grid area.
  private func showsNoMatch(visibleAssets: [AssetRef]) -> Bool {
    queryHidesAll(visibleAssets) && !showsFolderTiles
  }

  private var isEmpty: Bool {
    vm.assets.isEmpty && vm.subfolders.isEmpty && hostSlots.headerFolder(in: vm) == nil
  }

  /// Thumbnail provider for normal (local) mode.
  @State var localProvider = ThumbnailProvider.local()
  @AppStorage(RustGridPreference.defaultsKey) private var useRustGrid = false
  @State private var rustGridPlace = RustGridPlace()

  /// Drives the selective-paste sheet (#944) — a toggle per
  /// `AdjustmentGroup`, presented from the selection bar's "Paste
  /// Selected Groups…" button.
  @State var adjustmentDraft: AdjustmentTransferDraft?

  private static let topAnchorID = "browse-grid-top"

  public init(
    vm: BrowseViewModel,
    sessions: Binding<[AssetRef.ID: EditSession]>,
    sessionBuffer: BrowseSessionBuffer<AssetRef.ID, EditSession>,
    displayMode: Binding<GridDisplayMode>? = nil,
    onGrantPhotosAccess: (() -> Void)? = nil,
    onNavigateFolder: ((URL) -> Void)? = nil,
    currentRootBookmark: Data? = nil,
    onDropAssetsOnFolder: ((URL, Data, Set<AssetRef.ID>?, Bool) -> Void)? = nil,
    onOpenEditor: ((AssetRef) -> Void)? = nil,
    onPrimeVisibleCell: ((AssetRef) async -> Void)? = nil,
    onReadGridFilterMetadata: (
      @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata
    )? = nil,
    onMergePanorama: (() -> Void)? = nil,
    onEditMetadata: (() -> Void)? = nil,
    onBatchRename: (() -> Void)? = nil,
    onExportRecipes: (() -> Void)? = nil,
    onExport: (([AssetRef]) -> Void)? = nil,
    onMove: (([AssetRef.ID]) -> Void)? = nil,
    header: BrowseHeaderModel? = nil,
    phone: BrowsePhoneHooks? = nil,
    onTrashAssets: (([AssetRef.ID]) -> Void)? = nil,
    clipboard: AdjustmentClipboard? = nil
  ) {
    self.vm = vm
    self._sessions = sessions
    self.sessionBuffer = sessionBuffer
    self.displayMode = displayMode
    self.onGrantPhotosAccess = onGrantPhotosAccess
    self.onNavigateFolder = onNavigateFolder
    self.currentRootBookmark = currentRootBookmark
    self.onDropAssetsOnFolder = onDropAssetsOnFolder
    self.onOpenEditor = onOpenEditor
    self.onPrimeVisibleCell = onPrimeVisibleCell
    self.onReadGridFilterMetadata = onReadGridFilterMetadata
    self.onMergePanorama = onMergePanorama
    self.onEditMetadata = onEditMetadata
    self.onBatchRename = onBatchRename
    self.onExportRecipes = onExportRecipes
    self.onExport = onExport
    self.onMove = onMove
    self.header = header
    self.phone = phone
    self.onTrashAssets = onTrashAssets
    self.clipboard = clipboard
  }

  public var body: some View {
    hostSlots.contained(grid)
  }

  private var grid: some View {
    let filtered =
      onReadGridFilterMetadata == nil
      ? vm.assets : vm.gridAssets(sessions: sessions)
    let visibleAssets = header == nil ? filtered : vm.arrangedOrder(filtered, sessions: sessions)
    let visibleIDs = Set(visibleAssets.map(\.id))
    let head = activeHeader
    let drawsRustGrid =
      RustGridPreference.drawsGrid(enabled: useRustGrid, in: vm)
      && !queryHidesAll(visibleAssets) && !listsRows
    let actions = vm.isSelecting ? selectionActions(shown: visibleAssets, all: filtered) : nil
    return VStack(spacing: 0) {
      if head == nil {
        filterBar(matchingCount: visibleAssets.count)
          .padding(.vertical, 8)
      }
      ZStack(alignment: .top) {
        // The grid itself — always in the hierarchy so SwiftUI doesn't
        // tear it down when assets briefly go empty during a source
        // switch. We fade it under the empty-state only when nothing is
        // loaded at all.
        ScrollViewReader { proxy in
          Group {
            if drawsRustGrid {
              rustGrid(visibleAssets: visibleAssets)
            } else {
              scrollGrid(
                visibleAssets: visibleAssets, sectionAssets: filtered, visibleIDs: visibleIDs
              )
              .task {
                await Task.yield()
                if let id = rustGridPlace.takeTopPhoto() { proxy.scrollTo(id, anchor: .top) }
              }
            }
          }
          .background(MapleTokens.bg)
          .opacity(isEmpty ? 0 : 1)
          // Empty state — only when the folder has zero folders AND zero
          // images. An OVERLAY of the scroll view, not a ZStack sibling
          // (#3536): on macOS the split view's detail column is hosted in a
          // scroll container that sizes the column to the content's IDEAL
          // height, and a free-floating `maxHeight: .infinity` sibling has no
          // honest ideal — the Photos empty state grew the column to twice
          // the viewport and the panel (with its Connect button) centred
          // below the window. The scroll view is always viewport-sized, so
          // its overlay is too.
          // A search in an empty local folder still says where else it would
          // find something, so its no-match comes before the empty state.
          .overlay {
            if let header, showsNoMatch(visibleAssets: visibleAssets) {
              BrowseNoMatch(
                vm: vm, placeName: header.title, readMetadata: onReadGridFilterMetadata,
                reload: reloadFolder
              )
              .background(MapleTokens.bg)
            } else if isEmpty {
              BrowseEmptyState(
                vm: vm, onGrantPhotosAccess: onGrantPhotosAccess, onImport: head?.onImport
              )
              .frame(maxWidth: .infinity, maxHeight: .infinity)
              .background(MapleTokens.bg)
            }
          }
          .onChange(of: vm.selectedID) { _, newID in
            // Minimum scroll — bring the cell into view only when it's
            // outside the viewport. `.center` re-centered every click,
            // and the resulting mid-click layout shift made rapid taps
            // land on the wrong cell. Keyboard arrow nav still works:
            // when the next/prev cell is offscreen, SwiftUI scrolls just
            // enough to expose it.
            if let id = newID, !takesOwnTap(id) { proxy.scrollTo(id, anchor: nil) }
          }
          .task {
            // Preview replaces the Browse surface. When Back creates this
            // scroll view again, selectedID is already set, so onChange does
            // not fire and the grid otherwise starts at the first row.
            await Task.yield()
            guard !Task.isCancelled,
              let id = vm.selectedID,
              vm.assets.contains(where: { $0.id == id })
            else { return }
            proxy.scrollTo(id, anchor: nil)
          }
          .onChange(of: vm.listingGeneration) { proxy.scrollTo(Self.topAnchorID, anchor: .top) }
        }

        // Error banner at the top of the grid.
        if let err = vm.loadError {
          ErrorBanner(
            message: err.localizedDescription,
            onRetry: { Task { await vm.retryLastLoad() } },
            onDismiss: { vm.loadError = nil }
          )
          .padding(8)
        }
      }
      .overlay(alignment: .bottom) {
        if let actions { SelectionBar(actions: actions, showsMore: head == nil) }
      }

      if let controller = clipboard?.batchTransfers {
        BatchAdjustmentProgressView(controller: controller, library: batchLibrary)
      }
    }
    .modifier(
      BrowseFrame(
        model: head, vm: vm, sessions: sessions, shown: filtered,
        readMetadata: onReadGridFilterMetadata, reload: reloadFolder,
        onNavigateFolder: onNavigateFolder, listsRows: listsRows, isInspecting: $isInspecting,
        inspector: isPhone || isCompact ? nil : inspector(), selectionRows: actions?.rows ?? [])
    )
    .modifier(SelectionTrashPrompt(candidates: $trashCandidates, vm: vm, onTrash: onTrashAssets))
    #if os(iOS)
      .toolbar(head != nil ? .hidden : .automatic, for: .navigationBar)
    #endif
    .sheet(item: $adjustmentDraft) { draft in
      AdjustmentGroupPickerSheet(
        draft: draft,
        onApply: { request in
          adjustmentDraft = nil
          guard let controller = clipboard?.batchTransfers else { return }
          Task {
            await controller.start(request: request, targets: draft.targets, library: draft.library)
          }
        }, onCancel: { adjustmentDraft = nil })
    }
    // macOS maps the hardware Delete key to trash via `onDeleteCommand`;
    // iOS doesn't ship that modifier (the iOS/iPad trash path is the
    // multi-select action bar and the per-tile context menu).
    #if os(macOS)
      .onDeleteCommand {
        guard let onTrashAssets else { return }
        onTrashAssets(activeSelectionIDs())
      }
    #endif
    .keyboardShortcuts(
      vm: vm,
      sessions: $sessions,
      sessionBuffer: sessionBuffer,
      visibleAssets: visibleAssets,
      // #944: ⌘C/⌘V are only claimed when a clipboard is wired
      // (production always wires one; previews don't).
      onCopyAdjustments: clipboard != nil ? { copyAdjustments() } : nil,
      onPasteAdjustments: clipboard != nil
        ? { pasteAdjustments() } : nil,
      movesByRow: listsRows,
      movesByLine: head != nil && vm.arrangesGrid && !listsRows && !drawsRustGrid,
      onOpenSelected: { vm.selectedVisibleAsset(sessions: sessions).map(openRow) }
    )
  }

  /// `sectionAssets` still holds folded sections' photos, so their headers
  /// stay on screen to unfold them; `visibleAssets` leaves them out.
  private func scrollGrid(
    visibleAssets: [AssetRef], sectionAssets: [AssetRef], visibleIDs: Set<AssetRef.ID>
  ) -> some View {
    ScrollView {
      VStack(spacing: 0) {
        Color.clear.frame(height: 0).id(Self.topAnchorID)
        normalGrid(
          visibleAssets: visibleAssets, sectionAssets: sectionAssets, visibleIDs: visibleIDs
        )
        // UITest sentinel — the harness uses
        // `app.otherElements["browse-grid"]` to confirm browse
        // mode is active before driving thumbnail selection.
        .accessibilityIdentifier("browse-grid")
        .padding(.vertical, 8)
        .padding(.horizontal, header?.style.margin ?? 8)
        // Bottom padding so the last row isn't hidden under
        // the selection bar when it's shown.
        .padding(.bottom, vm.isSelecting ? SelectionBar.clearance : 0)
      }
    }
    .accessibilityIdentifier("browse-scroll")
    #if os(iOS)
      .scrollDismissesKeyboard(.immediately)
      .modifier(
        PhoneGridPinch(
          vm: vm, pinch: pinch, storedColumns: $storedColumns, count: visibleAssets.count,
          isPhone: isPhone))
    #endif
  }

  // MARK: - Normal grid (local assets + subfolders)

  /// Includes folder cells in the `leading:` slot, desktop badge overlays, multi-select, and session priming.
  @ViewBuilder
  private func normalGrid(
    visibleAssets: [AssetRef], sectionAssets: [AssetRef], visibleIDs: Set<AssetRef.ID>
  ) -> some View {
    VStack(alignment: .leading, spacing: 0) {
      hostSlots.header(in: vm).modifier(scrollsWithPinch)
      // Sub-folders first — Finder-style — in their own tile section
      // above the images (#3099). Hidden during multi-select so only
      // image tiles can be checked; the phone keeps them, so the photos
      // don't jump when selecting starts.
      if showsFolderTiles {
        FolderTileSection(spacing: header == nil ? FolderTile.spacing : TransitTokens.space[1]) {
          ForEach(isPhone ? vm.subfoldersLastFirst : vm.subfolders, id: \.self) { url in
            // Single tap navigates into the folder; the tile's
            // button style gives press feedback before the grid
            // reloads.
            FolderTile(
              url: url,
              holding: vm.holdingLabel(of: url),
              rootBookmark: currentRootBookmark,
              onDropAssets: onDropAssetsOnFolder,
              onNavigate: { onNavigateFolder?(url) }
            )
          }
        }
        .allowsHitTesting(!vm.isSelecting)
        .accessibilityHidden(vm.isSelecting)
        .modifier(scrollsWithPinch)
      }
      if showsFolderTiles, queryHidesAll(visibleAssets), let header {
        BrowseNoMatch(
          vm: vm, placeName: header.title, readMetadata: onReadGridFilterMetadata,
          reload: reloadFolder
        )
        .padding(.horizontal, -header.style.margin)
      } else {
        arrangedGrid(
          visibleAssets: visibleAssets, sectionAssets: sectionAssets, visibleIDs: visibleIDs)
      }
    }
    // ScrollViewReader uses the element's `.id` as the scrollTo anchor.
    // ForEach inside PhotoGrid tags each element by `element.id` (AssetRef.ID),
    // which is the same value `vm.selectedID` holds — so scrollTo works.
  }

  /// The shared Rust grid (#6600, #6604): photos only. On the Mac a click
  /// selects and a double-click or Return opens; on iPad a tap opens.
  private func rustGrid(visibleAssets: [AssetRef]) -> some View {
    let open = { (asset: AssetRef) in
      vm.selectedID = asset.id
      if !hostSlots.hostOpens(asset) { onOpenEditor?(asset) }
    }
    // The same folders, in the same order, as the SwiftUI grid's tiles.
    let folders = hostSlots.showsSubfolders(in: vm) ? vm.subfolders : []
    let hostHeader =
      hostSlots.headerFolder(in: vm) == nil
      ? nil
      : AnyView(
        VStack(alignment: .leading, spacing: 0) {
          hostSlots.header(in: vm, keptWhileSelecting: true)
        }
        .padding(.top, 8)
        .padding(.horizontal, header?.style.margin ?? 8))
    #if os(macOS)
      return RustPhotoGrid(
        folders: folders,
        assets: visibleAssets,
        source: vm.currentSource,
        selectedID: vm.selectedID,
        provider: localProvider,
        header: hostHeader,
        listing: vm.listingGeneration,
        place: rustGridPlace,
        onSelect: { asset in vm.selectedID = asset.id },
        onOpen: open,
        onOpenFolder: { url in onNavigateFolder?(url) }
      )
    #else
      return RustPhotoGrid(
        folders: folders,
        foldersReversed: isPhone,
        assets: visibleAssets,
        source: vm.currentSource,
        selectedID: vm.selectedID,
        provider: localProvider,
        header: hostHeader,
        listing: vm.listingGeneration,
        place: rustGridPlace,
        onOpen: { asset, frame in
          guard let phone else { return open(asset) }
          tapPhoneTile(asset, frame: frame, phone: phone)
        },
        onOpenFolder: { url in onNavigateFolder?(url) }
      )
    #endif
  }

  // MARK: - Overlay derivation

  /// Desktop badge overlays for one asset, derived from `sessions[asset.id]`.
  /// Matches the original LibraryCell `.desktop` badge derivation exactly.
  var gridSelection: Set<AssetRef.ID> {
    vm.isSelecting ? vm.selectedIDs : (vm.selectedID.map { Set([$0]) } ?? [])
  }

  /// A tile dragged from inside a larger selection carries the whole
  /// selection; photos are resolved once, when the drag starts.
  func dragPayload(for asset: AssetRef, visibleIDs: Set<AssetRef.ID>) -> DraggedAssetPayload {
    let active =
      vm.isSelecting
      ? vm.selectedIDs.intersection(visibleIDs)
      : (vm.selectedID.flatMap { visibleIDs.contains($0) ? Set([$0]) : nil } ?? [])
    guard active.contains(asset.id), active.count > 1 else {
      return DraggedAssetPayload(ids: [asset.id], resolveAssets: { [asset] })
    }
    return DraggedAssetPayload(ids: Array(active)) {
      vm.assets.filter { active.contains($0.id) }
    }
  }

  func desktopOverlays(for asset: AssetRef) -> GridCellOverlays {
    let session = sessions[asset.id] ?? sessionBuffer.session(for: asset.id)
    let cullFlag = session?.culling.flag ?? .none
    return GridCellOverlays(
      rating: session?.culling.stars ?? 0,
      flag: cullFlag == .none ? nil : cullFlag,
      isVideo: false,
      style: .desktop,
      hidden: session?.culling.hidden ?? false,
      livePhoto: asset.livePhoto?.role
    )
  }

}
