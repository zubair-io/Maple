// AssetFilmstrip.swift — the horizontal filmstrip over a list of assets
// (#625). The band itself is Maple UI's; this loads each thumbnail.
//
// Filesystem-backed assets load with `source == nil`; sourceless (PhotoKit
// / SMB) assets need the source threaded in so `ThumbnailLoader`'s
// bytes-provider path can resolve them (#875 item 4a).

import MapleRender
import MapleUI
import SwiftUI

public struct AssetFilmstrip: View {
  /// The band's fixed height — Preview insets its still by it.
  public static let height = MuiFilmstripRowMetrics.height

  let assets: [AssetRef]
  let activeID: AssetRef.ID?
  var source: (any ImageSource)? = nil
  let onSelect: (AssetRef) -> Void

  public init(
    assets: [AssetRef],
    activeID: AssetRef.ID?,
    source: (any ImageSource)? = nil,
    onSelect: @escaping (AssetRef) -> Void
  ) {
    self.assets = assets
    self.activeID = activeID
    self.source = source
    self.onSelect = onSelect
  }

  public var body: some View {
    MuiFilmstripRow(
      items: assets, activeId: activeID, identifier: "editor-filmstrip", label: \.displayName,
      onSelect: onSelect
    ) { asset, isActive, shape in
      AsyncThumbnail(asset: asset, source: source) { decoded in
        MuiFilmstripTile(image: decoded, isActive: isActive, shape: shape)
      }
    }
  }
}
