import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

#if os(macOS)
  import AppKit
#endif

/// The grid's photos as the More menu arranges them (#6699, #6791): in a
/// folder screen's own head, on justified lines folded under days or
/// cameras; elsewhere one run in listing order.
extension BrowseGrid {
  @ViewBuilder
  func arrangedGrid(
    visibleAssets: [AssetRef], sectionAssets: [AssetRef], visibleIDs: Set<AssetRef.ID>
  ) -> some View {
    if listsRows {
      BrowseList(
        vm: vm, sections: vm.arrangedSections(sectionAssets, sessions: sessions),
        sessions: sessions, provider: localProvider,
        onClick: { asset in clickRow(asset, visibleAssets: visibleAssets) },
        onOpen: openRow,
        onLoad: { asset in await onPrimeVisibleCell?(asset) },
        dragPayload: { asset in dragPayload(for: asset, visibleIDs: visibleIDs) },
        contextMenu: cellContextMenu(for:))
    } else if header != nil, vm.arrangesGrid, !isPhone || vm.knowsShapes {
      JustifiedPhotoGrid(
        vm: vm, sessions: sessions, assets: sectionAssets,
        cells: photoGrid(
          visibleAssets, columns: .responsiveBySizeClass,
          displayMode: vm.knowsShapes ? .fill : resolvedDisplayMode,
          visibleAssets: visibleAssets, visibleIDs: visibleIDs),
        isInspecting: isInspecting)
    } else {
      #if os(iOS)
        let columns: ColumnStrategy =
          isPhone
          ? .fixed(
            LibraryGridZoom.validatedColumns(storedColumns), spacing: LibraryGridZoom.spacing)
          : .responsiveBySizeClass
      #else
        let columns = ColumnStrategy.responsiveBySizeClass
      #endif
      let cells = photoGrid(
        visibleAssets, columns: columns, displayMode: resolvedDisplayMode,
        visibleAssets: visibleAssets, visibleIDs: visibleIDs)
      #if os(iOS)
        if isPhone {
          ColumnPinchCells(pinch: pinch, storedColumns: $storedColumns, cells: cells)
        } else {
          cells
        }
      #else
        cells
      #endif
    }
  }

  /// For what sits above the photos, which a phone's pinch moves along.
  var scrollsWithPinch: some ViewModifier {
    #if os(iOS)
      ColumnPinchHeader(pinch: pinch)
    #else
      EmptyModifier()
    #endif
  }

  #if os(iOS)
    /// The same menu for the Rust grid, which opens it itself.
    func photoMenuRows(for asset: AssetRef) -> [PhotoMenuRow] {
      [
        assetRename.map { renameRow(for: asset, renameCtx: $0) },
        onTrashAssets.map { trashRow(for: asset, onTrashAssets: trashFromMenu($0)) },
      ].compactMap { $0 }
    }
  #endif

  /// A phone asks first.
  private func trashFromMenu(
    _ onTrashAssets: @escaping ([AssetRef.ID]) -> Void
  ) -> ([AssetRef.ID]) -> Void {
    isPhone ? { trashCandidates = $0 } : onTrashAssets
  }

  /// A photo's right-click menu (#2653, #2658), shared by the grid and the
  /// List; nil when no item applies.
  func cellContextMenu(for asset: AssetRef) -> AnyView? {
    // Reveal in Finder (#2658) rides in the same per-cell menu
    // as Move to Trash rather than a second closure threaded
    // through every Mac/iPad/iPhone shell — it needs no
    // external wiring (NSWorkspace is a direct OS call), it's
    // macOS-only (no Finder on iOS/iPadOS), and it self-gates
    // on `revealEligible` so the item is HIDDEN — not shown
    // disabled — for PhotoKit/SMB assets that have no
    // on-disk `primaryURL`.
    #if os(macOS)
      let showReveal = revealEligible(asset)
      let showCopy = true
    #else
      let showReveal = false
      let showCopy = false
    #endif
    guard onTrashAssets != nil || showReveal || showCopy || assetRename != nil else {
      return nil
    }
    return AnyView(
      Group {
        #if os(macOS)
          copyMenuItem(for: asset)
        #endif
        if let assetRename {
          renameMenuItem(for: asset, renameCtx: assetRename)
        }
        if let onTrashAssets {
          trashMenuItem(for: asset, onTrashAssets: trashFromMenu(onTrashAssets))
        }
        #if os(macOS)
          if showReveal {
            revealMenuItem(for: asset)
          }
        #endif
      }
    )
  }

  /// The Mac shows the List when the folder keeps it (#6742).
  var listsRows: Bool {
    #if os(macOS)
      header != nil && vm.arrangesGrid && vm.arrangement.layout == .list
    #else
      false
    #endif
  }

  func openRow(_ asset: AssetRef) {
    vm.selectedID = asset.id
    if !hostSlots.hostOpens(asset) { onOpenEditor?(asset) }
  }

  /// A row click selects and a double-click opens, as the Mac grid's do;
  /// while selecting a click checks the row, and Shift checks every row
  /// from the last one.
  private func clickRow(_ asset: AssetRef, visibleAssets: [AssetRef]) {
    #if os(macOS)
      let event = NSApp.currentEvent
    #endif
    guard vm.isSelecting else {
      #if os(macOS)
        if (event?.clickCount ?? 1) >= 2 { return openRow(asset) }
      #endif
      vm.selectedID = asset.id
      return
    }
    #if os(macOS)
      if (event?.modifierFlags ?? NSEvent.modifierFlags).contains(.shift) {
        selectionAnchorID = vm.selectRange(
          from: selectionAnchorID, to: asset.id, in: visibleAssets)
        return
      }
    #endif
    vm.toggleSelected(asset.id)
    selectionAnchorID = asset.id
  }

  private func photoGrid(
    _ assets: [AssetRef], columns: ColumnStrategy, displayMode: GridDisplayMode,
    visibleAssets: [AssetRef], visibleIDs: Set<AssetRef.ID>
  ) -> PhotoGrid<AssetRef> {
    PhotoGrid(
      data: assets,
      columns: columns,
      provider: localProvider,
      displayMode: displayMode,
      selection: gridSelection,
      onAppearItem: { asset in
        guard vm.currentSource is PhotoKitSource else { return }
        Task { await vm.loadMorePhotoKitIfNeeded(appearing: asset.id) }
      },
      onLoadItem: { asset in await onPrimeVisibleCell?(asset) },
      multiSelectChecked: vm.isSelecting
        ? { asset in
          vm.selectedIDs.contains(asset.id)
        } : nil,
      // Drag-onto-source-tree (#2646). PhotoKit has no user-writable
      // path to relocate, so on iOS it is not a drag source; on macOS
      // it drags out to Finder as its exported original (#6002) and a
      // sidebar drop reports that it can't move. Every other asset
      // (local, SMB) is draggable; if the dragged tile is part of a
      // larger active selection, the WHOLE selection rides along
      // ("multi-select drag carries the whole selection if the
      // dragged item is part of it").
      //
      // Performance (#2646 review finding): this closure runs once
      // per VISIBLE cell on every render — a `vm.assets.filter` here
      // was an O(library size) scan per cell, so scrolling a 50k-
      // asset library re-ran millions of comparisons a frame. Build
      // the payload straight from the (already O(1)-membership) `Set`
      // of selected ids instead — O(selection size), not O(library
      // size). Original files are resolved in grid order once, when
      // the drag starts (#4632). Internal drop routing likewise
      // restores grid order once in `performAssetDrop`.
      dragPayload: { asset in
        #if os(iOS)
          guard !isPhone, asset.thumbnailProvenance != .photoKit,
            !(vm.currentSource is PhotoKitSource)
          else { return nil }
        #endif
        return dragPayload(for: asset, visibleIDs: visibleIDs)
      },
      contextMenuItems: { (asset: AssetRef) in cellContextMenu(for: asset) },
      renameOverlay: { asset in AnyView(GridCellRenameCaption(asset: asset)) },
      onSelectedFrameChange: phone?.onSelectedFrameChange,
      isHidden: phone?.hiddenTileID.map { hidden in { $0.id == hidden } },
      onTap: { asset, frame in
        #if os(iOS)
          if let phone { return tapPhoneTile(asset, frame: frame, phone: phone) }
        #endif
        if vm.isSelecting {
          #if os(macOS)
            if (NSApp.currentEvent?.modifierFlags ?? NSEvent.modifierFlags).contains(.shift) {
              selectionAnchorID = vm.selectRange(
                from: selectionAnchorID, to: asset.id, in: visibleAssets)
            } else {
              vm.toggleSelected(asset.id)
              selectionAnchorID = asset.id
            }
          #else
            vm.toggleSelected(asset.id)
          #endif
        } else {
          // Normal mode: tap opens the editor, unless the host takes it or
          // the Info pane is open, where the first tap shows the photo there.
          let showsInPane = isInspecting && activeHeader != nil && vm.selectedID != asset.id
          vm.selectedID = asset.id
          guard !showsInPane else { return }
          if !hostSlots.hostOpens(asset) { onOpenEditor?(asset) }
        }
      },
      makeItem: { asset in
        PhotoGridItem(
          local: asset, source: vm.currentSource,
          overlays: desktopOverlays(for: asset))
      }
    )
  }
}

/// A folding run's header: a chevron, the day or camera, and what it holds.
struct BrowseSectionHeader: View {
  let section: BrowseSection
  let isFolded: Bool
  let toggle: () -> Void

  var body: some View {
    Button(action: toggle) {
      HStack(spacing: TransitTokens.space[2]) {
        MuiIcon(name: isFolded ? "chevron_right" : "expand_more", size: .xs)
          .foregroundStyle(MuiTokens.textMuted)
        Text(section.title)
          .font(MuiTokens.transitFont(TransitTokens.Typography.body))
          .fontWeight(.bold)
          .foregroundStyle(MuiTokens.textMain)
        Text(section.detail)
          .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
          .foregroundStyle(MuiTokens.textMuted)
        Spacer(minLength: 0)
      }
      .frame(minHeight: TransitTokens.target)
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .padding(.top, TransitTokens.space[2])
    .accessibilityLabel("\(section.title), \(section.detail)")
    .accessibilityValue(isFolded ? "Folded" : "Open")
    .accessibilityHint(isFolded ? "Shows these photos" : "Hides these photos")
    .accessibilityAddTraits(.isHeader)
    .accessibilityIdentifier("browse-section-\(section.id)")
  }
}
