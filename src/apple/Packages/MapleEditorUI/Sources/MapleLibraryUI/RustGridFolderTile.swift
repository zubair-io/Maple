// RustGridFolderTile.swift — the bitmap the Rust photo grid shows for a
// sub-folder (#6628): `FolderTile`'s 180 × 64 design, rendered at the atlas
// cell's width into the top of the cell, which is all the grid samples.

import MapleRender
import MapleTheme
import MapleUI
import SwiftUI

/// `FolderTile`'s label and ground, without the button and drop target.
private struct RustGridFolderTileView: View {
  let name: String

  var body: some View {
    HStack(spacing: 10) {
      MuiIcon(name: "folder", size: .md)
        .font(.system(size: 20))
        .foregroundStyle(MapleTokens.primary)
      Text(name)
        .font(MapleTokens.Typography.body)
        .foregroundStyle(MapleTokens.textMain)
        .lineLimit(1)
        .truncationMode(.tail)
      Spacer(minLength: 0)
    }
    .padding(.horizontal, 14)
    .frame(width: FolderTile.width, height: FolderTile.height)
    .background(MapleTokens.surface)
  }
}

enum RustGridFolderTile {
  /// The tile for `url` in a `side` × `side` atlas cell. SwiftUI renders only
  /// on the main actor; the copy into RGBA8 happens off it.
  @MainActor
  static func rgba(for url: URL, side: Int, colorScheme: ColorScheme) async -> [UInt8]? {
    let renderer = ImageRenderer(
      content: RustGridFolderTileView(name: url.lastPathComponent)
        .environment(\.colorScheme, colorScheme))
    renderer.scale = CGFloat(side) / FolderTile.width
    guard let image = renderer.cgImage else { return nil }
    return await Task.detached(priority: .userInitiated) {
      RustGridSurface.topAlignedTile(from: image, side: side)
    }.value
  }
}
