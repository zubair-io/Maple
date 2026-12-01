// AssetFilmstripRail.swift — the floating filmstrip rail over a list of
// assets (#1555, #3402).
//
// The canvas-first editor and the fast static Preview mount this in the same
// place, regular size class only, so the strip doesn't move when the user
// taps Edit. The rail itself is Maple UI's; this loads each thumbnail and
// passes the editor's palette.

import MapleRender
import MapleTheme
import MapleUI
import SwiftUI

public struct AssetFilmstripRail: View {
  let assets: [AssetRef]
  let activeID: AssetRef.ID?
  /// Source the assets came from — forwarded to `ThumbnailLoader` so the
  /// sourceless thumb path (PhotoKit / SMB) can resolve.
  var source: (any ImageSource)? = nil
  /// `editor` (default) under `EditorView`, `preview` under `PreviewView`,
  /// so UI automation can tell the two mounts apart.
  var identifierPrefix: String = "editor"
  let onSelect: (AssetRef) -> Void

  public init(
    assets: [AssetRef],
    activeID: AssetRef.ID?,
    source: (any ImageSource)? = nil,
    identifierPrefix: String = "editor",
    onSelect: @escaping (AssetRef) -> Void
  ) {
    self.assets = assets
    self.activeID = activeID
    self.source = source
    self.identifierPrefix = identifierPrefix
    self.onSelect = onSelect
  }

  static let palette = MuiFilmstripRailPalette(
    panel: ProTokens.bg.opacity(ProGlass.opacity), thumb: ProTokens.panel,
    chevron: ProTokens.textMuted)

  public var body: some View {
    MuiFilmstripRail(
      items: assets, activeId: activeID, palette: Self.palette,
      identifierPrefix: identifierPrefix, label: \.displayName, onSelect: onSelect
    ) { asset, isActive, shape in
      AsyncThumbnail(asset: asset, source: source) { decoded in
        MuiFilmstripTile(image: decoded, isActive: isActive, shape: shape)
      }
    }
  }
}
