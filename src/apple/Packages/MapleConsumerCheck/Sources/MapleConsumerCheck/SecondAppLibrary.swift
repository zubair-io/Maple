// SecondAppLibrary.swift — the library's parts, arranged by an app that is
// not Maple. How they are laid out and navigated between is the app's own.

import MapleCanvasUI
import MapleLibrary
import MapleLibraryUI
import SwiftUI

/// Sources tree, browse grid and detail panel side by side, with the fast
/// preview over them for the selected photo.
public struct SecondAppLibrary: View {
  @State private var browse = BrowseViewModel()
  @State private var selection: LibrarySelection = .none
  @State private var sessions: [AssetRef.ID: EditSession] = [:]
  @State private var sessionBuffer = BrowseSessionBuffer<AssetRef.ID, EditSession>()
  @State private var previewing: AssetRef?
  let onEdit: (AssetRef) -> Void

  public init(onEdit: @escaping (AssetRef) -> Void) {
    self.onEdit = onEdit
  }

  /// What this app adds to Maple's library views: its own line above a
  /// folder's photos and under the folder's row, a strip beside the grid,
  /// a photo tap it handles itself, and its own listing of a folder that
  /// holds only folders.
  private var hostSlots: LibraryHostSlots {
    LibraryHostSlots(
      folderHeader: { folder in
        AnyView(
          VStack(alignment: .leading) {
            Text(folder.lastPathComponent)
            if browse.assets.isEmpty {
              ForEach(browse.subfolders, id: \.self) { Text($0.lastPathComponent) }
            }
          })
      },
      hidesSubfolders: { _ in browse.assets.isEmpty },
      gridContainer: { grid in
        AnyView(
          HStack(spacing: 0) {
            grid
            Text(browse.currentFolderURL?.lastPathComponent ?? "No folder").frame(width: 120)
          })
      },
      onOpenAsset: { asset in
        guard browse.currentFolderURL != nil else { return false }
        previewing = asset
        return true
      },
      selectedFolderAccessory: { folder, depth in
        AnyView(Text(folder.lastPathComponent).padding(.leading, CGFloat(depth) * 12))
      },
      sourceSections: { selection in AnyView(SecondAppServerSection(selection: selection)) })
  }

  public var body: some View {
    HStack(spacing: 0) {
      sourcesTree.frame(width: 260)
      BrowseGrid(
        vm: browse, sessions: $sessions, sessionBuffer: sessionBuffer,
        onOpenEditor: { previewing = $0 })
      DetailPanel(session: browse.selectedID.flatMap { sessions[$0] }).frame(width: 300)
    }
    .environment(\.libraryHostSlots, hostSlots)
    .overlay {
      if let asset = previewing {
        PreviewView(
          asset: asset, assets: browse.assets, source: browse.currentSource, sessions: $sessions,
          onDismiss: { previewing = nil }, onEdit: onEdit, onSelectAsset: { previewing = $0 })
      }
    }
  }

  private var sourcesTree: some View {
    LibrarySidebar(
      selection: $selection,
      onAddFolder: {},
      onPickFolder: { _ in },
      onRemoveFolder: { _ in },
      onPickAncestor: { _, _ in },
      onCreateFolder: { _, _, _ in },
      onRenameFolder: { _, _, _ in },
      onTrashFolder: { _, _ in },
      onPickPhotosFilter: { _ in },
      onRequestPhotosAccess: {},
      onAddSMB: {},
      onPickSMB: { _ in },
      onCreateSMBFolder: { _, _, _ in })
  }
}

/// The second app's own section of the sources tree: one row per folder on
/// its server. A row is the selected one while the tree's selection holds it.
public struct SecondAppServerSection: View {
  public struct Row: Hashable, Sendable {
    public let account: String
    public let folder: Int

    public init(account: String, folder: Int) {
      self.account = account
      self.folder = folder
    }
  }

  public static let rows = [1, 2].map { Row(account: "second.test/ada", folder: $0) }

  @Binding var selection: LibrarySelection

  /// Whether the app took photos dropped on a row; with none, it declines.
  let onDropPhotos: (Set<AssetRef.ID>, Row) -> Bool

  public init(
    selection: Binding<LibrarySelection>,
    onDropPhotos: @escaping (Set<AssetRef.ID>, Row) -> Bool = { _, _ in false }
  ) {
    _selection = selection
    self.onDropPhotos = onDropPhotos
  }

  public var body: some View {
    VStack(alignment: .leading) {
      ForEach(Self.rows, id: \.self) { row in
        Button("Server folder \(row.folder)") { selection = .host(row) }
          .fontWeight(selection == .host(row) ? .bold : .regular)
          .sourcesTreeRow(
            id: "second-app:\(row.account)/\(row.folder)", isSelected: selection == .host(row))
          .assetOrFileDropDestination(
            isTargeted: { _ in }, assets: { onDropPhotos($0, row) }, files: { _ in false })
      }
    }
  }
}

/// A grid of the second app's own photos on Maple's grid: each tile is built
/// from plain values with a badge for a state only that app has, the last
/// tile asks for the next page, a tap hands the photo back, and on the Mac a
/// tile can be dragged out and copied.
public struct SecondAppBadgedGrid: View {
  private let provider = ThumbnailProvider.local()

  public static func item(source: SecondAppRemoteSource, asset: AssetRef) -> PhotoGridItem {
    PhotoGridItem(
      id: asset.sourcelessThumbnailKey,
      displayName: asset.displayName,
      thumbnailSource: .local(asset, source: ImageSourceBox(source)),
      overlays: GridCellOverlays(
        badge: GridCellBadge(icon: "cloud", accessibilityLabel: "Kept on the server only")))
  }

  public static func items(source: SecondAppRemoteSource, assets: [AssetRef]) -> [PhotoGridItem] {
    assets.map { item(source: source, asset: $0) }
  }

  let source: SecondAppRemoteSource
  let assets: [AssetRef]
  let onOpen: (AssetRef) -> Void
  let onReachEnd: () -> Void

  public init(
    source: SecondAppRemoteSource, assets: [AssetRef],
    onOpen: @escaping (AssetRef) -> Void = { _ in }, onReachEnd: @escaping () -> Void = {}
  ) {
    self.source = source
    self.assets = assets
    self.onOpen = onOpen
    self.onReachEnd = onReachEnd
  }

  public var body: some View {
    ScrollView {
      PhotoGrid(
        data: assets,
        columns: .fixed(4, spacing: 6),
        provider: provider,
        displayMode: .fit,
        onAppearItem: { asset in
          if asset.id == assets.last?.id { onReachEnd() }
        },
        dragPayload: Self.dragPayload,
        contextMenuItems: Self.contextMenu,
        onTap: { asset, _ in onOpen(asset) },
        makeItem: { Self.item(source: source, asset: $0) })
    }
  }

  #if os(macOS)
    private static let dragPayload: ((AssetRef) -> DraggedAssetPayload?)? = { asset in
      DraggedAssetPayload(ids: [asset.id]) { [asset] }
    }

    private static let contextMenu: ((AssetRef) -> AnyView?)? = { asset in
      AnyView(CopyPhotosMenuItem(identifier: "second-app.copy.\(asset.displayName)") { [asset] })
    }
  #else
    private static let dragPayload: ((AssetRef) -> DraggedAssetPayload?)? = nil
    private static let contextMenu: ((AssetRef) -> AnyView?)? = nil
  #endif
}
