// LibraryGrid.swift — responsive-program S2 (#623). Responsive photo
// grid for the Library tab.
//
// Spec: docs/design/responsive-program/s2-library-grid.md.
//
// Pinch-to-resize (Photos-style): the grid sits in one of a few column
// tiers (`LibraryGridZoom.columnTiers`, persisted under
// `cm.library.gridColumns`). A pinch moves continuously between tiers — the
// cells grow or shrink and re-flow under the fingers, the photo under the
// pinch stays put, a tick fires as the nearest tier changes, and release
// springs to the nearest tier. A `LazyVGrid` cannot be re-laid out
// continuously, so for the duration of a pinch the lazy grid is hidden and
// the visible slice of cells is drawn by `InterpolatedGridLayout`, whose
// per-cell frames blend between the two tiers the pinch is between. When
// the spring settles, the lazy grid switches to that tier and the scroll
// offset is shifted by exactly what the focal photo moved, so swapping the
// overlay out is invisible.
//
// Preview hand-off: a tap reports the tile's frame and the `PreviewHero`
// grows the photo out of it (see `PhoneTabShell`); paging in Preview moves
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

    /// Persisted column tier. Read through `columns` so a stale value from
    /// an older tier list can never produce an unknown layout.
    @AppStorage("cm.library.gridColumns") private var storedColumns = LibraryGridZoom.defaultColumns
    private var columns: Int { LibraryGridZoom.validatedColumns(storedColumns) }

    /// The live pinch, if one is in progress (or springing to rest).
    @State private var pinch: PinchSession?
    /// Flips back to false when the magnify gesture ends OR is cancelled by
    /// the system — `onEnded` alone never fires for a cancellation, which
    /// would leave the overlay up for good.
    @GestureState private var isMagnifying = false
    @State private var scrollPosition = ScrollPosition()
    /// Scroll geometry the pinch reads on demand. A reference type on
    /// purpose: it is written every scroll frame, and a value in `@State`
    /// would re-render the whole grid on each one.
    @State private var scroll = ScrollGeometryBox()
    /// The id the grid itself just tapped, so the selection change that tap
    /// produces is not mistaken for Preview paging (which scrolls the grid).
    @State private var lastTappedID: AssetRef.ID?

    private static let scrollSpace = "library-grid-scroll"
    /// Release spring: quick enough to read as a snap, soft enough that a
    /// re-flow of every visible cell never overshoots into the next tier.
    private static let settleSpring = Animation.spring(response: 0.42, dampingFraction: 0.86)
    /// A hand-back shift smaller than this is sub-pixel: not worth a scroll.
    private static let minimumShift: CGFloat = 0.5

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
      onReadGridFilterMetadata: (@MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata)? = nil,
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
        } else if useRustGrid && !(vm.currentSource is PhotoKitSource) {
          // The shared Rust grid (#6604): photos only, a tap opens. Photos
          // libraries keep the SwiftUI grid, which pages them in. The filter
          // bar stays: its task is what loads the filter metadata.
          VStack(spacing: 0) {
            if !vm.assets.isEmpty, let onReadGridFilterMetadata {
              GridFilterBar(
                vm: vm, readMetadata: onReadGridFilterMetadata,
                matchingCount: visibleAssets.count
              )
              .padding(.vertical, 8)
            }
            RustPhotoGrid(
              // The same folders, in the same order, as the SwiftUI grid's
              // tiles; none while selecting, so a tap can't navigate away.
              folders: hostSlots.showsSubfolders(in: vm) && !vm.isSelecting ? vm.subfolders : [],
              foldersReversed: true,
              assets: visibleAssets,
              spacing: RustGridSpacing(
                columns: columns, gap: LibraryGridZoom.spacing, padding: LibraryGridZoom.spacing,
                radius: ThumbnailImage.cornerRadius),
              source: vm.currentSource,
              selectedID: vm.selectedID,
              provider: provider,
              onOpen: { asset, frame in
                vm.selectedID = asset.id
                if !hostSlots.hostOpens(asset) { onOpenEditor(asset, frame) }
              },
              onOpenFolder: onNavigateFolder
            )
            .ignoresSafeArea(.container, edges: .bottom)
          }
        } else {
          grid(visibleAssets: visibleAssets)
        }
        PhoneSelectionControls(
          vm: vm, displayedAssets: visibleAssets, clipboard: clipboard,
          onMergePanorama: onMergePanorama, onEditMetadata: onEditMetadata,
          onBatchRename: onBatchRename, onTrashAssets: onTrashAssets,
          onExport: onExport, onMove: onMove
        )
      }
      .accessibilityElement(children: .contain)
      .accessibilityIdentifier("library-grid")
      // Maple surface behind the grid (incl. behind the translucent bars) so the
      // Library matches BrowseGrid — Copilot review on #1646.
      .background(MapleTokens.bg.ignoresSafeArea())
    }

    private func grid(visibleAssets: [AssetRef]) -> some View {
      ScrollViewReader { proxy in
        ScrollView {
          VStack(alignment: .leading, spacing: 0) {
            hostSlots.header(in: vm)
            if !vm.assets.isEmpty, let onReadGridFilterMetadata {
              GridFilterBar(
                vm: vm, readMetadata: onReadGridFilterMetadata,
                matchingCount: visibleAssets.count
              )
              .padding(.vertical, 8)
            }
            // Sub-folders first (Finder-style) in their own tile section
            // above the images (#3099) — the same `FolderTile` the desktop
            // BrowseGrid renders. Order stays reversed per #782 so the
            // first-level folders read newest/last-first on the phone.
            if !vm.subfolders.isEmpty && hostSlots.showsSubfolders(in: vm) {
              FolderTileSection {
                ForEach(Array(vm.subfolders.reversed()), id: \.self) { url in
                  FolderTile(url: url) { onNavigateFolder(url) }
                }
              }
              .allowsHitTesting(!vm.isSelecting)
              .accessibilityHidden(vm.isSelecting)
            }
            PhotoGrid(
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
            // While a pinch is live the lazy grid keeps the scroll
            // content's size but the overlay does the drawing — and
            // it must neither take taps (its cells sit at the old
            // tier's positions) nor speak to VoiceOver twice.
            .opacity(pinch == nil ? 1 : 0)
            .allowsHitTesting(pinch == nil)
            .accessibilityHidden(pinch != nil)
            .overlay(alignment: .topLeading) {
              if let pinch {
                pinchOverlay(pinch, assets: visibleAssets)
              }
            }
            .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .named(Self.scrollSpace)) }) {
              frame in
              scroll.gridFrame = frame
              // Drop stale overlay geometry after rotation or resize.
              if let pinch, abs(frame.width - pinch.width) > 0.5 {
                abandonPinch(pinch)
              }
            }
          }
          .padding(LibraryGridZoom.spacing)
          .padding(.bottom, vm.isSelecting ? 112 : 0)
        }
        .coordinateSpace(.named(Self.scrollSpace))
        .scrollPosition($scrollPosition)
        .onChange(of: vm.listingGeneration) { scrollPosition.scrollTo(edge: .top) }
        .onScrollGeometryChange(for: ScrollGeometry.self, of: { $0 }) { _, geometry in
          scroll.geometry = geometry
        }
        .simultaneousGesture(magnifyGesture)
        .onChange(of: isMagnifying) { _, active in
          // The system cancelled the pinch (a phone call, a system
          // gesture): settle from the last value we saw.
          if !active, let pinch, !pinch.isSettling {
            settlePinch(magnification: pinch.lastMagnification)
          }
        }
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
      }
    }

    // `currentSource` is unobserved; a copy taken by the parent is stale when a share connects.
    private func makeItem(_ asset: AssetRef) -> PhotoGridItem {
      PhotoGridItem(local: asset, source: vm.currentSource, overlays: overlays(for: asset))
    }

    // MARK: - Pinch-to-resize

    private var magnifyGesture: some Gesture {
      MagnifyGesture(minimumScaleDelta: 0.01)
        .updating($isMagnifying) { _, state, _ in state = true }
        .onChanged { value in
          // Finish the old spring before reading live geometry for a new pinch.
          if let settling = pinch, settling.isSettling {
            swapPinchOut(settling, columns: settling.interpolation.settledColumns)
            return
          }
          if pinch == nil {
            beginPinch(at: value.startLocation)
          }
          updatePinch(magnification: value.magnification)
        }
        .onEnded { value in
          settlePinch(magnification: value.magnification)
        }
    }

    private func beginPinch(at startLocation: CGPoint) {
      let frame = scroll.gridFrame
      let assets = displayedAssets
      guard frame.width > 0, !assets.isEmpty else { return }
      let geometry = LibraryGridZoom.Geometry(width: frame.width, count: assets.count)
      // The finger's point in grid coordinates, and the photo under it.
      let focal = CGPoint(x: startLocation.x - frame.minX, y: startLocation.y - frame.minY)
      guard let cell = geometry.focalCell(at: focal, columns: columns) else { return }
      // Draw cells within two viewports of the focal photo at each tier.
      guard
        let slice = geometry.overlaySlice(
          focalIndex: cell.index, focalFraction: cell.fraction,
          reach: 2 * scroll.geometry.containerSize.height)
      else { return }
      let interpolation = LibraryGridZoom.interpolation(
        baseColumns: columns, magnification: 1, width: frame.width)
      pinch = PinchSession(
        baseColumns: columns,
        geometry: geometry,
        focalIndex: cell.index,
        focalFraction: cell.fraction,
        focalPoint: focal,
        slice: slice,
        interpolation: interpolation,
        nearestColumns: columns,
        lastMagnification: 1,
        isSettling: false,
        scrollRoom: scroll.room(
          geometry: geometry, baseColumns: columns, targetColumns: interpolation.to)
      )
    }

    private func updatePinch(magnification: CGFloat) {
      guard var session = pinch, !session.isSettling else { return }
      session.lastMagnification = magnification
      session.interpolation = LibraryGridZoom.interpolation(
        baseColumns: session.baseColumns, magnification: magnification, width: session.width)
      session.scrollRoom = scroll.room(
        geometry: session.geometry, baseColumns: session.baseColumns,
        targetColumns: session.interpolation.to)
      let nearest = LibraryGridZoom.nearestColumns(
        cellWidth: LibraryGridZoom.cellSize(columns: session.baseColumns, width: session.width)
          * magnification,
        width: session.width)
      if nearest != session.nearestColumns {
        session.nearestColumns = nearest
        #if canImport(UIKit)
          UISelectionFeedbackGenerator().selectionChanged()
        #endif
      }
      // Gesture-driven: no implicit animation, the fingers are the clock.
      var transaction = Transaction()
      transaction.disablesAnimations = true
      withTransaction(transaction) { pinch = session }
    }

    private func settlePinch(magnification: CGFloat) {
      guard var session = pinch, !session.isSettling else { return }
      session.lastMagnification = magnification
      let live = LibraryGridZoom.interpolation(
        baseColumns: session.baseColumns, magnification: magnification, width: session.width)
      let target = live.settledColumns
      session.isSettling = true
      // Spring the blend to the chosen tier (and any rubber-band back to
      // rest). `Interpolation` keeps `from`/`to` fixed for the spring;
      // only `progress`/`overscale` move — `InterpolatedGridLayout` and the
      // overlay's offset both animate from those.
      let rest = LibraryGridZoom.Interpolation(
        from: live.from, to: live.to, progress: target == live.to && live.to != live.from ? 1 : 0,
        overscale: 1)
      var start = session
      start.interpolation = live
      var end = session
      end.interpolation = rest
      var snap = Transaction()
      snap.disablesAnimations = true
      withTransaction(snap) { pinch = start }
      withAnimation(Self.settleSpring, completionCriteria: .logicallyComplete) {
        pinch = end
      } completion: {
        swapPinchOut(end, columns: target)
      }
      #if canImport(UIKit)
        if target != session.baseColumns {
          UIImpactFeedbackGenerator(style: .light).impactOccurred()
        }
      #endif
    }

    /// Hand drawing back to the lazy grid at the settled tier. The grid's
    /// focal photo moves to its place in the new tier; shifting the scroll
    /// offset by that same amount puts it exactly where the overlay was
    /// showing it, so the swap is invisible. All in one non-animated
    /// transaction so the relayout and the scroll land on the same frame.
    private func swapPinchOut(_ session: PinchSession, columns target: Int) {
      guard pinch?.isSettling == true else { return }
      // The overlay is showing the focal photo `shift` points below where
      // the lazy grid will lay it out; scrolling up by that much puts the
      // real tile exactly there. (`shift` is already clamped to the room
      // the scroll view has, so this never asks for an offset it cannot
      // reach and then jumps.)
      let shift = session.overlayShift(at: session.interpolation)
      var transaction = Transaction()
      transaction.disablesAnimations = true
      withTransaction(transaction) {
        storedColumns = target
        if abs(shift) > Self.minimumShift {
          scrollPosition.scrollTo(y: scroll.geometry.contentOffset.y - shift)
        }
        pinch = nil
      }
    }

    /// Drop the overlay without a hand-back shift (the geometry it was
    /// computed against is gone): the lazy grid lays out at the tier the
    /// pinch was heading for.
    private func abandonPinch(_ session: PinchSession) {
      var transaction = Transaction()
      transaction.disablesAnimations = true
      withTransaction(transaction) {
        storedColumns = session.interpolation.settledColumns
        pinch = nil
      }
    }

    @ViewBuilder
    private func pinchOverlay(_ session: PinchSession, assets: [AssetRef]) -> some View {
      let interpolation = session.interpolation
      let focalNow = session.focalPoint(at: interpolation)
      let baseHeight = session.geometry.gridHeight(columns: session.baseColumns)
      // Clamped: a PhotoKit page can land (or a folder reload shrink the
      // list) while the pinch is live. The layout's first index is the
      // clamped one so the cells it lays out are the ones iterated.
      let slice = session.slice.clamped(to: assets.indices)
      InterpolatedGridLayout(
        geometry: session.geometry,
        from: interpolation.from,
        to: interpolation.to,
        progress: interpolation.progress,
        firstIndex: slice.lowerBound
      ) {
        ForEach(Array(assets[slice])) { asset in
          PhotoThumbnailCell(
            item: makeItem(asset),
            provider: provider,
            displayMode: displayMode,
            isSelected: vm.isSelecting
              ? vm.selectedIDs.contains(asset.id) : vm.selectedID == asset.id,
            multiSelectChecked: vm.isSelecting
              ? vm.selectedIDs.contains(asset.id) : nil,
            onTap: { _ in }
          )
        }
      }
      .frame(width: session.width, height: baseHeight, alignment: .topLeading)
      // Rubber-band past the end tiers: scale about the focal photo.
      .scaleEffect(
        interpolation.overscale,
        anchor: UnitPoint(x: focalNow.x / session.width, y: focalNow.y / max(1, baseHeight))
      )
      // Keep the focal photo under the fingers as the tiers re-flow: the
      // overlay slides by exactly what that photo moved — within the room
      // the scroll view will have at the target tier, so the hand-back to
      // the lazy grid can always reproduce it (at the very top of the grid
      // the photo drifts instead, as it does in Photos).
      .offset(y: session.overlayShift(at: interpolation))
      .allowsHitTesting(false)
      .accessibilityHidden(true)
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
