// RustGridFolderTile.swift — the square bitmap the Rust photo grid shows for
// a sub-folder (#6628). The host draws it with native text at the grid's
// cell size and delivers it like a thumbnail, so the shared Rust core stays
// unaware of folders.

import MapleRender
import MapleTheme
import SwiftUI

/// The folder tile as a SwiftUI view, laid out at `designSide` points and
/// rendered at the atlas cell size.
private struct RustGridFolderTileView: View {
  static let designSide: CGFloat = 180

  let name: String

  var body: some View {
    VStack(spacing: 10) {
      Image(systemName: "folder.fill")
        .font(.system(size: 56))
        .foregroundStyle(MapleTokens.primary)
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
  /// The tile for `url` as sRGB RGBA8, `side` pixels square.
  @MainActor
  static func rgba(for url: URL, side: Int, colorScheme: ColorScheme) -> [UInt8]? {
    let renderer = ImageRenderer(
      content: RustGridFolderTileView(name: url.lastPathComponent)
        .environment(\.colorScheme, colorScheme))
    renderer.scale = CGFloat(side) / RustGridFolderTileView.designSide
    guard let image = renderer.cgImage else { return nil }
    return RustGridSurface.tile(from: image, side: side)
  }
}
