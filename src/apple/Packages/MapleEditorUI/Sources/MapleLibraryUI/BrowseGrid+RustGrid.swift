// BrowseGrid+RustGrid.swift — Browse's photos and folders in the shared Rust
// grid, under the same header as the standard grid.

import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

extension BrowseGrid {
  /// The shared Rust grid (#6600, #6604): photos only. On the Mac a click
  /// selects and a double-click or Return opens; on iPad a tap opens.
  func rustGrid(visibleAssets: [AssetRef]) -> some View {
    let open = { (asset: AssetRef) in
      vm.selectedID = asset.id
      if !hostSlots.hostOpens(asset) { onOpenEditor?(asset) }
    }
    // The same folders, in the same order, as the SwiftUI grid's tiles.
    let folders = hostSlots.showsSubfolders(in: vm) ? vm.subfolders : []
    let holdings = Dictionary(
      folders.compactMap { url in vm.holdingLabel(of: url).map { (url, $0) } },
      uniquingKeysWith: { first, _ in first })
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
        folderHoldings: holdings,
        assets: visibleAssets,
        spacing: rustGridSpacing,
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
        folderHoldings: holdings,
        foldersReversed: isPhone,
        assets: visibleAssets,
        spacing: rustGridSpacing,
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
        menuRows: { asset in
          vm.selectedID = asset.id
          return photoMenuRows(for: asset)
        },
        onOpenFolder: { url in onNavigateFolder?(url) }
      )
    #endif
  }

  /// Starts the tiles under the folder's name. A phone keeps the grid's own
  /// margin, which leaves room for two columns.
  private var rustGridSpacing: RustGridSpacing? {
    guard let style = header?.style, style != .phone else { return nil }
    return RustGridSpacing(
      columns: nil, gap: FolderTile.spacing, padding: style.margin,
      radius: FolderTile.cornerRadius)
  }
}
