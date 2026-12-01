// MuiFilmstripRow.swift — Maple UI Molecules-L2 (unified-component-
// catalog.md §3). A horizontal band of 44 pt thumbnails (#625), with a
// 1.5 pt inset stroke on the active one.
//
// The host draws each thumbnail: it is given the item, whether it is the
// active one and the tile's shape, and usually returns a `MuiFilmstripTile`.

import SwiftUI

public enum MuiFilmstripRowMetrics {
  /// The band's fixed height, for hosts that inset their content by it.
  public static let height: CGFloat = 48
  /// No generated spacing token has this value (8 and 16 are the nearest).
  static let edgeInset: CGFloat = 12
}

/// An item for hosts whose thumbnails are plain image URLs.
public struct MuiFilmstripItem: Identifiable, Sendable {
  public let id: String
  public let url: URL?
  public let alt: String

  public init(id: String, url: URL?, alt: String) {
    self.id = id
    self.url = url
    self.alt = alt
  }
}

extension MuiFilmstripTile where Content == MuiImage {
  /// A tile showing an item's image URL.
  public init(item: MuiFilmstripItem, isActive: Bool, shape: MuiFilmstripTileShape) {
    self.init(isActive: isActive, shape: shape) {
      MuiImage(url: item.url, alt: item.alt, fit: .fill, radius: .none)
    }
  }
}

public struct MuiFilmstripRow<Item: Identifiable, Tile: View>: View {
  let items: [Item]
  let activeId: Item.ID?
  let identifier: String
  let label: (Item) -> String
  let onSelect: (Item) -> Void
  let tile: (Item, Bool, MuiFilmstripTileShape) -> Tile

  public init(
    items: [Item], activeId: Item.ID?, identifier: String = "filmstrip",
    label: @escaping (Item) -> String, onSelect: @escaping (Item) -> Void,
    @ViewBuilder tile: @escaping (_ item: Item, _ isActive: Bool, _ shape: MuiFilmstripTileShape) -> Tile
  ) {
    self.items = items
    self.activeId = activeId
    self.identifier = identifier
    self.label = label
    self.onSelect = onSelect
    self.tile = tile
  }

  public var body: some View {
    ScrollView(.horizontal, showsIndicators: false) {
      LazyHStack(spacing: MuiTokens.spacingXs) {
        ForEach(items) { item in
          cell(item)
        }
      }
      .padding(.horizontal, MuiFilmstripRowMetrics.edgeInset)
    }
    .frame(height: MuiFilmstripRowMetrics.height)
    .background(MuiTokens.bg)
    .accessibilityIdentifier(identifier)
  }

  private func cell(_ item: Item) -> some View {
    let isActive = item.id == activeId
    return Button {
      onSelect(item)
    } label: {
      tile(item, isActive, .row)
    }
    .buttonStyle(.plain)
    .accessibilityLabel(label(item))
    .accessibilityAddTraits(isActive ? .isSelected : [])
  }
}

#Preview("MuiFilmstripRow") {
  MuiFilmstripRow(
    items: (1...3).map { MuiFilmstripItem(id: "\($0)", url: nil, alt: "Frame \($0)") },
    activeId: "2", label: \.alt, onSelect: { _ in }
  ) { item, isActive, shape in
    MuiFilmstripTile(item: item, isActive: isActive, shape: shape)
  }
  .padding()
  .background(MuiTokens.bg)
}
