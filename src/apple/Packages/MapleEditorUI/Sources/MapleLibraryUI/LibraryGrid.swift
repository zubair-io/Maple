// LibraryGrid.swift — responsive-program S2 (#623). The square photo grid
// of a narrow iPad window.
//
// Spec: docs/design/responsive-program/s2-library-grid.md.
//
// Pinch-to-resize lives in ColumnPinch.swift.
//
// Preview hand-off: a tap reports the tile's frame and the `PreviewHero`
// grows the photo out of it (see `PhoneShell`); paging in Preview moves
// `vm.selectedID`, and the grid scrolls that photo's tile into view while
// it is covered and reports its frame, so a close always has a live tile
// to shrink back into.

#if os(iOS)

  import MapleCanvasUI
  import MapleLibrary
  import MapleTheme
  import SwiftUI
  #if canImport(UIKit)
    import UIKit
  #endif

  public struct LibraryGrid: View {

    let vm: BrowseViewModel
    @Binding var sessions: [AssetRef.ID: EditSession]
    let sessionBuffer: BrowseSessionBuffer<AssetRef.ID, EditSession>
    @Binding var displayMode: GridDisplayMode

    /// A tile tap: the asset and its tile's window-space frame, for the
    /// Preview hero to grow out of.
    let onOpenEditor: (AssetRef, CGRect) -> Void
    let onPrimeVisibleCell: (AssetRef) async -> Void
    var onReadGridFilterMetadata:
      (@MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata)? = nil
    /// Tap on a sub-folder tile — drills the grid into that folder.
    let onNavigateFolder: (URL) -> Void
    /// Fired by the empty state's "Connect" button when `vm.photosAuthNeeded`
    /// is true. Same closure `BrowseGrid` gets on Mac / iPad — without it the
    /// panel renders disabled and the phone has no route to the system
    /// permission prompt at all (#2924). `nil` in previews.
    var onGrantPhotosAccess: (() -> Void)? = nil
    /// Live window-space frame of the selected photo's tile, for the
    /// Preview hero to grow from and shrink back into.
    var onSelectedFrameChange: ((CGRect) -> Void)? = nil
    /// The photo whose tile is blanked while the Preview hero carries it.
    var hiddenTileID: AssetRef.ID? = nil
    var onMergePanorama: (() -> Void)? = nil
    var onEditMetadata: (() -> Void)? = nil
    var onBatchRename: (() -> Void)? = nil
    var onTrashAssets: (([AssetRef.ID]) -> Void)? = nil
    var onExport: (([AssetRef]) -> Void)? = nil
    var onMove: (([AssetRef.ID]) -> Void)? = nil
    var clipboard: AdjustmentClipboard? = nil

    /// Local-only thumbnail provider.
    @State private var provider = ThumbnailProvider.local()
    @AppStorage(RustGridPreference.defaultsKey) private var useRustGrid = false
    @State private var rustGridPlace = RustGridPlace()

    /// Persisted column tier. Read through `columns` so a stale value from
    /// an older tier list can never produce an unknown layout.
    @AppStorage(ColumnPinch.storageKey) private var storedColumns = LibraryGridZoom.defaultColumns
    private var columns: Int { LibraryGridZoom.validatedColumns(storedColumns) }

    @State private var pinch = ColumnPinch()
    /// The id the grid itself just tapped, so the selection change that tap
    /// produces is not mistaken for Preview paging (which scrolls the grid).
    @State private var lastTappedID: AssetRef.ID?

    /// Mirrors `BrowseGrid.isEmpty` — the empty state takes over only when
    /// the source yields neither images nor sub-folders.
    @Environment(\.libraryHostSlots) private var hostSlots

    private var isEmpty: Bool {
      vm.assets.isEmpty && vm.subfolders.isEmpty && hostSlots.headerFolder(in: vm) == nil
    }

    private var displayedAssets: [AssetRef] {
      onReadGridFilterMetadata == nil ? vm.assets : vm.gridAssets(sessions: sessions)
    }

    public init(
      vm: BrowseViewModel,
      sessions: Binding<[AssetRef.ID: EditSession]>,
      sessionBuffer: BrowseSessionBuffer<AssetRef.ID, EditSession>,
      displayMode: Binding<GridDisplayMode>,
      onOpenEditor: @escaping (AssetRef, CGRect) -> Void,
      onPrimeVisibleCell: @escaping (AssetRef) async -> Void,
      onReadGridFilterMetadata: (
        @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata
      )? = nil,
      onNavigateFolder: @escaping (URL) -> Void,
      onGrantPhotosAccess: (() -> Void)? = nil,
      onSelectedFrameChange: ((CGRect) -> Void)? = nil,
      hiddenTileID: AssetRef.ID? = nil,
      onMergePanorama: (() -> Void)? = nil,
      onEditMetadata: (() -> Void)? = nil,
      onBatchRename: (() -> Void)? = nil,
      onTrashAssets: (([AssetRef.ID]) -> Void)? = nil,
      onExport: (([AssetRef]) -> Void)? = nil,
      onMove: (([AssetRef.ID]) -> Void)? = nil,
      clipboard: AdjustmentClipboard? = nil
    ) {
      self.vm = vm
      self._sessions = sessions
      self.sessionBuffer = sessionBuffer
      self._displayMode = displayMode
      self.onOpenEditor = onOpenEditor
      self.onPrimeVisibleCell = onPrimeVisibleCell
      self.onReadGridFilterMetadata = onReadGridFilterMetadata
      self.onNavigateFolder = onNavigateFolder
      self.onGrantPhotosAccess = onGrantPhotosAccess
      self.onSelectedFrameChange = onSelectedFrameChange
      self.hiddenTileID = hiddenTileID
      self.onMergePanorama = onMergePanorama
      self.onEditMetadata = onEditMetadata
      self.onBatchRename = onBatchRename
      self.onTrashAssets = onTrashAssets
      self.onExport = onExport
      self.onMove = onMove
      self.clipboard = clipboard
    }

    public var body: some View {
      hostSlots.contained(gridSurface)
    }

    private var gridSurface: some View {
      let visibleAssets = displayedAssets
      return ZStack(alignment: .bottomLeading) {
        // Zero images and zero sub-folders — hand the surface to the
        // shared overlay, which explains WHY it's empty (permission
        // panel / spinner / load error / no source picked). Before
        // #2924 this branch didn't exist and the phone rendered an
        // empty ScrollView, i.e. nothing.
        if isEmpty {
          BrowseEmptyState(vm: vm, onGrantPhotosAccess: onGrantPhotosAccess)
        } else if RustGridPreference.drawsGrid(enabled: useRustGrid, in: vm) {
          // The shared Rust grid (#6604): photos only, a tap opens. What sits
          // above the tiles scrolls away with them, as in the SwiftUI grid.
          let hasHeader =
            hostSlots.headerFolder(in: vm) != nil
            || needsFilterRow(matchingCount: visibleAssets.count)
          RustPhotoGrid(
            // The same folders, in the same order, as the SwiftUI grid's tiles.
            folders: hostSlots.showsSubfolders(in: vm) ? vm.subfolders : [],
            foldersReversed: true,
            assets: visibleAssets,
            spacing: RustGridSpacing(
              columns: LibraryGridZoom.defaultColumns, gap: LibraryGridZoom.spacing,
              padding: LibraryGridZoom.spacing,
              radius: ThumbnailImage.cornerRadius),
            level: RustGridLevel(zoom: LibraryGridZoom.rustZoom(columns: storedColumns)) {
              storedColumns = LibraryGridZoom.columns(rustZoom: $0)
            },
            source: vm.currentSource,
            selectedID: vm.selectedID,
            provider: provider,
            header: hasHeader
              ? AnyView(
                rowsAbovePhotos(matchingCount: visibleAssets.count, keptWhileSelecting: true)
                  .padding([.top, .horizontal], LibraryGridZoom.spacing)) : nil,
            listing: vm.listingGeneration,
            place: rustGridPlace,
            onOpen: { asset, frame in
              vm.selectedID = asset.id
              if !hostSlots.hostOpens(asset) { onOpenEditor(asset, frame) }
            },
            onOpenFolder: onNavigateFolder
          )
          .ignoresSafeArea(.container, edges: .bottom)
        } else {
          grid(visibleAssets: visibleAssets)
        }
        PhoneSelectionControls(
          vm: vm, displayedAssets: visibleAssets, clipboard: clipboard,
          onMergePanorama: onMergePanorama, onEditMetadata: onEditMetadata,
          onBatchRename: onBatchRename, onTrashAssets: onTrashAssets,
          onExport: onExport, onMove: onMove,
          onEditCulling: { photos, edit in
            await SelectionCulling.apply(
              edit, to: photos, session: { sessions[$0] ?? sessionBuffer.session(for: $0) },
              prime: onPrimeVisibleCell)
          }
        )
      }
      .overlay(alignment: .topLeading) { filterButton }
      .accessibilityElement(children: .contain)
      .accessibilityIdentifier("library-grid")
      // Maple surface behind the grid (incl. behind the translucent bars) so the
      // Library matches BrowseGrid — Copilot review on #1646.
      .background(MapleTokens.bg.ignoresSafeArea())
    }

    /// Filters and Select in one button over the photos (#6904). It stays
    /// while the folder has photos, also when the filter hides them all, and
    /// reads what the filter needs whether its menu is open or not.
    @ViewBuilder
    private var filterButton: some View {
      if showsFilterButton, let onReadGridFilterMetadata {
        GridFilterButton(
          vm: vm,
          displayMode: RustGridPreference.drawsGrid(enabled: useRustGrid, in: vm)
            ? nil : $displayMode
        )
        .padding(GridFilterButton.margin)
        .padding(.top, GridFilterButton.topMargin - GridFilterButton.margin)
        .modifier(GridFilterLoader(vm: vm, readMetadata: onReadGridFilterMetadata))
      }
    }

    /// A host's header, then the filter's own message. The button floats over
    /// photos but beside these; without them it needs a row of its own above
    /// folder tiles. The header goes while selecting. A host may ask for the
    /// photo count beside the button instead, which nothing removes.
    private func rowsAbovePhotos(
      matchingCount: Int, keptWhileSelecting: Bool = false
    ) -> some View {
      GridFilterRoom(
        button: showsFilterButton
          ? CGSize(width: GridFilterButton.roomWidth, height: GridFilterButton.roomHeight) : .zero
      ) {
        if showsPhotoCount { filterMessage(matchingCount: matchingCount, orCount: true) }
        hostSlots.header(in: vm, keptWhileSelecting: keptWhileSelecting)
        if showsFilterButton, !showsPhotoCount {
          if GridFilterMessage.isNeeded(in: vm, matchingCount: matchingCount) {
            filterMessage(matchingCount: matchingCount)
          } else if showsFolderTiles, !showsHeader(keptWhileSelecting: keptWhileSelecting) {
            Color.clear.frame(height: 0)
          }
        }
      }
    }

    /// The filter's own message, else how many photos it shows.
    @ViewBuilder
    private func filterMessage(matchingCount: Int, orCount: Bool = false) -> some View {
      if let onReadGridFilterMetadata,
        GridFilterMessage.isNeeded(in: vm, matchingCount: matchingCount)
      {
        GridFilterMessage(
          vm: vm, readMetadata: onReadGridFilterMetadata, matchingCount: matchingCount)
      } else if orCount {
        GridPhotoCount(line: GridPhotoCount.line(shown: matchingCount, of: vm.assets.count))
      }
    }

    private var showsPhotoCount: Bool { showsFilterButton && hostSlots.showsPhotoCount }

    private var showsFilterButton: Bool {
      !vm.assets.isEmpty && onReadGridFilterMetadata != nil
    }

    private var showsFolderTiles: Bool {
      !vm.subfolders.isEmpty && hostSlots.showsSubfolders(in: vm)
    }

    private func showsHeader(keptWhileSelecting: Bool) -> Bool {
      hostSlots.headerFolder(in: vm) != nil && (keptWhileSelecting || !vm.isSelecting)
    }

    private func needsFilterRow(matchingCount: Int) -> Bool {
      showsFilterButton
        && (hostSlots.showsPhotoCount || showsFolderTiles
          || GridFilterMessage.isNeeded(in: vm, matchingCount: matchingCount))
    }

    private func grid(visibleAssets: [AssetRef]) -> some View {
      ScrollViewReader { proxy in
        ScrollView {
          VStack(alignment: .leading, spacing: 0) {
            rowsAbovePhotos(matchingCount: visibleAssets.count)
              .modifier(ColumnPinchHeader(pinch: pinch))
            // Sub-folders first (Finder-style) in their own tile section
            // above the images (#3099) — the same `FolderTile` the desktop
            // BrowseGrid renders. Order stays reversed per #782 so the
            // first-level folders read newest/last-first on the phone.
            if showsFolderTiles {
              FolderTileSection {
                ForEach(vm.subfoldersLastFirst, id: \.self) { url in
                  FolderTile(url: url) { onNavigateFolder(url) }
                }
              }
              // The phone's tiles, which fill the width; that style leaves out
              // the gap before the photos.
              .environment(\.browseStyle, .phone)
              .padding(.bottom, FolderTile.sectionGap)
              .allowsHitTesting(!vm.isSelecting)
              .accessibilityHidden(vm.isSelecting)
              .modifier(ColumnPinchHeader(pinch: pinch))
            }
            ColumnPinchCells(
              pinch: pinch, storedColumns: $storedColumns,
              cells: PhotoGrid(
                data: visibleAssets,
                columns: .fixed(columns, spacing: LibraryGridZoom.spacing),
                provider: provider,
                displayMode: displayMode,
                selection: vm.isSelecting
                  ? vm.selectedIDs : (vm.selectedID.map { Set([$0]) } ?? []),
                onAppearItem: { asset in
                  Task { await vm.loadMorePhotoKitIfNeeded(appearing: asset.id) }
                },
                onLoadItem: { asset in await onPrimeVisibleCell(asset) },
                multiSelectChecked: vm.isSelecting
                  ? { asset in vm.selectedIDs.contains(asset.id) } : nil,
                onSelectedFrameChange: onSelectedFrameChange,
                isHidden: { $0.id == hiddenTileID },
                onTap: { asset, frame in
                  if vm.isSelecting {
                    lastTappedID = asset.id
                    vm.selectedID = asset.id
                    vm.toggleSelected(asset.id)
                    return
                  }
                  lastTappedID = asset.id
                  vm.selectedID = asset.id
                  #if canImport(UIKit)
                    UISelectionFeedbackGenerator().selectionChanged()
                  #endif
                  if !hostSlots.hostOpens(asset) { onOpenEditor(asset, frame) }
                },
                makeItem: makeItem
              )
            )
          }
          .padding(LibraryGridZoom.spacing)
          .padding(.bottom, vm.isSelecting ? SelectionBar.clearance : 0)
        }
        .modifier(
          ColumnPinchScroll(
            pinch: pinch, storedColumns: $storedColumns, count: visibleAssets.count)
        )
        .onChange(of: vm.listingGeneration) { pinch.scrollPosition.scrollTo(edge: .top) }
        .onChange(of: vm.selectedID) { _, newID in
          guard let newID else { return }
          if newID == lastTappedID {
            // Our own tap — the tile is under the finger; moving it now
            // would move the zoom's source mid-open.
            lastTappedID = nil
            return
          }
          lastTappedID = nil
          // Preview paged to a sibling: bring its tile into view (the
          // grid is covered, so this is invisible) so the pop's zoom
          // has a live tile to land on. Minimal scroll, no animation.
          proxy.scrollTo(newID, anchor: nil)
        }
        .task {
          await Task.yield()
          if let id = rustGridPlace.takeTopPhoto() { proxy.scrollTo(id, anchor: .top) }
        }
      }
    }

    // `currentSource` is unobserved; a copy taken by the parent is stale when a share connects.
    private func makeItem(_ asset: AssetRef) -> PhotoGridItem {
      PhotoGridItem(local: asset, source: vm.currentSource, overlays: overlays(for: asset))
    }

    // MARK: - Overlay derivation

    private func overlays(for asset: AssetRef) -> GridCellOverlays {
      let culling = (sessions[asset.id] ?? sessionBuffer.session(for: asset.id))?.culling
      return GridCellOverlays(
        rating: culling?.stars ?? 0,
        flag: culling.flatMap { $0.flag == .none ? nil : $0.flag },
        isVideo: false,
        style: .phone,
        hidden: culling?.hidden ?? false,
        livePhoto: asset.livePhoto?.role
      )
    }
  }
#endif
