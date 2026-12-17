// MuiFilmstripRail.swift — Maple UI Molecules-L2 (unified-component-
// catalog.md §3). A floating vertical filmstrip (#1555): a content-height
// panel of landscape thumbnails that a host centers on the leading edge. It
// does not span the full height; the panel caps its scroll area so a few
// photos make a short rail.
//
// Collapsing slides the panel fully off the leading edge and leaves only a
// small chevron tab, which stays on screen and brings the rail back. The
// thumbnails are unmounted while the rail is collapsed, so nothing loads
// while hidden.
//
// The host draws each thumbnail: it is given the item, whether it is the
// active one and the tile's size, and usually returns a `MuiFilmstripTile`.

import SwiftUI

/// The rail's dimensions, for hosts that lay other things out beside it.
public enum MuiFilmstripRailMetrics {
  public static let width: CGFloat = 110
  public static let tabWidth: CGFloat = 20
  public static let tabGap: CGFloat = 2
  /// The inset a host gives the rail from the leading edge; the rail slides
  /// off by its width plus this when collapsed.
  public static let leadingInset: CGFloat = 12
  static let thumbSpacing: CGFloat = 6
  /// Max height of the thumb-scroll area; beyond this the strip scrolls.
  static let scrollCap: CGFloat = 460
  static let thumbSize = CGSize(width: width - 16, height: ((width - 16) * 2 / 3).rounded())
}

/// The colours a host's theme may replace.
public struct MuiFilmstripRailPalette: Sendable {
  let panel: Color
  /// The placeholder under a thumbnail; a host passes it on to its tiles.
  public let thumb: Color
  let chevron: Color

  public init(panel: Color, thumb: Color, chevron: Color) {
    self.panel = panel
    self.thumb = thumb
    self.chevron = chevron
  }

  public static let tokens = MuiFilmstripRailPalette(
    panel: MuiTokens.surface, thumb: MuiTokens.surfaceAlt, chevron: MuiTokens.textMuted)
}

public struct MuiFilmstripRail<Item: Identifiable, Tile: View>: View {
  let items: [Item]
  let activeId: Item.ID?
  let palette: MuiFilmstripRailPalette
  /// Namespaces the accessibility identifiers for the host
  /// (`<prefix>-filmstrip-rail` / `<prefix>-filmstrip-tab`).
  let identifierPrefix: String
  let label: (Item) -> String
  let onSelect: (Item) -> Void
  let tile: (Item, Bool, MuiFilmstripTileShape) -> Tile

  public init(
    items: [Item], activeId: Item.ID?, palette: MuiFilmstripRailPalette = .tokens,
    identifierPrefix: String = "maple", label: @escaping (Item) -> String,
    onSelect: @escaping (Item) -> Void,
    @ViewBuilder tile:
      @escaping (_ item: Item, _ isActive: Bool, _ shape: MuiFilmstripTileShape) -> Tile
  ) {
    self.items = items
    self.activeId = activeId
    self.palette = palette
    self.identifierPrefix = identifierPrefix
    self.label = label
    self.onSelect = onSelect
    self.tile = tile
  }

  @State private var collapsed = false
  @State private var scrolledId: Item.ID?

  private var railWidth: CGFloat { MuiFilmstripRailMetrics.width }
  private var thumbSize: CGSize { MuiFilmstripRailMetrics.thumbSize }
  private var contentHeight: CGFloat {
    // n thumbnails have only (n-1) inter-thumb gaps — the last carries no
    // trailing spacing, so the rail hugs the thumbs exactly when few.
    let n = CGFloat(items.count)
    return n > 0 ? n * thumbSize.height + (n - 1) * MuiFilmstripRailMetrics.thumbSpacing : 0
  }

  public var body: some View {
    ZStack(alignment: .leading) {
      filmstripPanel
        .offset(x: collapsed ? -(railWidth + MuiFilmstripRailMetrics.leadingInset) : 0)
        .animation(.easeInOut(duration: 0.25), value: collapsed)
        // Hide from a11y while slid off — VoiceOver should not reach
        // thumb cells that are visually off-screen.
        .accessibilityHidden(collapsed)

      collapseTab
    }
    .accessibilityIdentifier("\(identifierPrefix)-filmstrip-rail")
  }

  // MARK: - Rail panel

  private var filmstripPanel: some View {
    VStack(spacing: MuiTokens.spacingSm) {
      if !collapsed {
        ScrollView(.vertical, showsIndicators: false) {
          LazyVStack(spacing: MuiFilmstripRailMetrics.thumbSpacing) {
            ForEach(items) { item in
              cell(item)
                .id(item.id)
            }
          }
          .scrollTargetLayout()
          .padding(.bottom, 2)
        }
        // Keeps the open photo in view: on open, when paging changes it,
        // and when the rail expands again.
        .scrollPosition(id: $scrolledId, anchor: .center)
        .onAppear { scrolledId = activeId }
        .onChange(of: activeId) { _, newId in
          withAnimation(.easeInOut(duration: 0.25)) { scrolledId = newId }
        }
        // Content-height up to the cap: the scroll area hugs the
        // thumbnails when there are few, scrolls when there are many.
        .frame(height: min(contentHeight, MuiFilmstripRailMetrics.scrollCap))
      }
    }
    .padding(MuiTokens.spacingSm)
    .frame(width: railWidth)
    .background(palette.panel, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
  }

  private func cell(_ item: Item) -> some View {
    let isActive = item.id == activeId
    return Button {
      onSelect(item)
    } label: {
      tile(item, isActive, .rail(size: thumbSize, fill: palette.thumb))
    }
    .buttonStyle(.plain)
    .accessibilityLabel(label(item))
    .accessibilityAddTraits(isActive ? .isSelected : [])
  }

  // MARK: - Collapse/expand tab

  /// Small chevron pill pinned at the leading edge. When the rail is
  /// expanded it sits just past the rail's trailing edge; when collapsed it
  /// is the only filmstrip affordance.
  private var collapseTab: some View {
    Button {
      withAnimation(.easeInOut(duration: 0.25)) { collapsed.toggle() }
    } label: {
      MuiIcon(name: collapsed ? "chevron.right" : "chevron.left", size: .xs)
        .font(.system(size: 10, weight: .semibold))
        .foregroundStyle(palette.chevron)
        .frame(width: MuiFilmstripRailMetrics.tabWidth, height: 36)
        .background(
          palette.panel,
          in: RoundedRectangle(cornerRadius: MuiTokens.radiusSm, style: .continuous)
        )
    }
    .buttonStyle(.plain)
    .accessibilityLabel(collapsed ? "Expand filmstrip" : "Collapse filmstrip")
    .accessibilityIdentifier("\(identifierPrefix)-filmstrip-tab")
    .offset(x: collapsed ? 0 : railWidth + MuiFilmstripRailMetrics.tabGap)
    .animation(.easeInOut(duration: 0.25), value: collapsed)
  }
}

#Preview("MuiFilmstripRail") {
  MuiFilmstripRail(
    items: (1...4).map { MuiFilmstripItem(id: "\($0)", url: nil, alt: "Frame \($0)") },
    activeId: "2", label: \.alt, onSelect: { _ in }
  ) { _, isActive, shape in
    MuiFilmstripTile(image: nil, isActive: isActive, shape: shape)
  }
  .padding()
  .background(MuiTokens.bg)
}
