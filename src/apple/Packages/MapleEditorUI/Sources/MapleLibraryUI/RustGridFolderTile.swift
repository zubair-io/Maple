// RustGridFolderTile.swift — the square bitmap the Rust photo grid shows for
// a sub-folder (#6628). The host draws it with native text at the grid's
// cell size and delivers it like a thumbnail, so the shared Rust core stays
// unaware of folders.

import MapleRender
import MapleTheme
import MapleUI
import SwiftUI

/// The folder tile as a SwiftUI view, laid out at `designSide` points and
/// rendered at the atlas cell size.
private struct RustGridFolderTileView: View {
  static let designSide: CGFloat = 180

  let name: String

  var body: some View {
    VStack(spacing: 10) {
      MuiIcon(name: "folder", size: .xl, filled: true, color: MapleTokens.primary)
        .scaleEffect(1.5)
        .frame(width: 54, height: 54)
      Text(name)
        .font(MapleTokens.Typography.body)
        .foregroundStyle(MapleTokens.textMain)
        .multilineTextAlignment(.center)
        .lineLimit(2)
        .truncationMode(.tail)
    }
    .padding(14)
    .frame(width: Self.designSide, height: Self.designSide)
    .background(MapleTokens.surface)
  }
}

enum RustGridFolderTile {
  /// The tile for `url`, `side` pixels square. SwiftUI renders only on the
  /// main actor; the copy into RGBA8 happens off it.
  @MainActor
  static func rgba(for url: URL, side: Int, colorScheme: ColorScheme) async -> [UInt8]? {
    let renderer = ImageRenderer(
      content: RustGridFolderTileView(name: url.lastPathComponent)
        .environment(\.colorScheme, colorScheme))
    renderer.scale = CGFloat(side) / RustGridFolderTileView.designSide
    guard let image = renderer.cgImage else { return nil }
    return await Task.detached(priority: .userInitiated) {
      RustGridSurface.tile(from: image, side: side)
    }.value
  }
}
