// MuiFilmstrip.swift — Maple UI Organisms · Collections
// (unified-component-catalog.md §4). The filmstrip in either orientation:
// Filmstrip Row along the bottom, or Filmstrip Rail on the leading edge.

import SwiftUI

public enum MuiFilmstripOrientation: Sendable {
  case horizontal, vertical
}

public struct MuiFilmstrip<Item: Identifiable, Tile: View>: View {
  let items: [Item]
  let orientation: MuiFilmstripOrientation
  let activeId: Item.ID?
  let label: (Item) -> String
  let onSelect: (Item) -> Void
  let tile: (Item, Bool, MuiFilmstripTileShape) -> Tile

  public init(
    items: [Item], orientation: MuiFilmstripOrientation = .horizontal, activeId: Item.ID?,
    label: @escaping (Item) -> String, onSelect: @escaping (Item) -> Void,
    @ViewBuilder tile: @escaping (_ item: Item, _ isActive: Bool, _ shape: MuiFilmstripTileShape) -> Tile
  ) {
    self.items = items
    self.orientation = orientation
    self.activeId = activeId
    self.label = label
    self.onSelect = onSelect
    self.tile = tile
  }

  public var body: some View {
    switch orientation {
    case .horizontal:
      MuiFilmstripRow(items: items, activeId: activeId, label: label, onSelect: onSelect, tile: tile)
    case .vertical:
      MuiFilmstripRail(items: items, activeId: activeId, label: label, onSelect: onSelect, tile: tile)
    }
  }
}

#Preview("MuiFilmstrip") {
  struct Demo: View {
    @State private var active: String? = "2"
    let orientation: MuiFilmstripOrientation

    var body: some View {
      MuiFilmstrip(
        items: (1...8).map { MuiFilmstripItem(id: "\($0)", url: nil, alt: "Frame \($0)") },
        orientation: orientation, activeId: active, label: \.alt, onSelect: { active = $0.id }
      ) { item, isActive, shape in
        MuiFilmstripTile(item: item, isActive: isActive, shape: shape)
      }
    }
  }
  return VStack(alignment: .leading, spacing: 16) {
    Demo(orientation: .horizontal)
    Demo(orientation: .vertical)
  }
  .padding()
  .background(MuiTokens.bg)
}
