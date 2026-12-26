import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

/// The Transit 5.4 folder grid (#6791): photos in their own shapes on lines
/// that fill the width, each day named in a gutter left of them, or in a bar
/// above them where the grid is narrow. Only what is near the viewport is
/// built; a photo keeps its view when lines re-form around it.
struct JustifiedPhotoGrid: View {
  let vm: BrowseViewModel
  let sessions: [AssetRef.ID: EditSession]
  /// Folded days' photos included, so their headings stay to unfold them.
  let assets: [AssetRef]
  /// The cells' looks and actions, the same as every other photo grid's.
  let cells: PhotoGrid<AssetRef>
  /// Outlines the photo the Info pane shows.
  let isInspecting: Bool
  @Environment(\.standardTileSize) private var standardSize
  @Environment(\.browseStyle) private var style
  @Environment(\.isBrowseIdle) private var isIdle
  /// The phone's day headings grow with the reader's text size.
  @ScaledMetric(relativeTo: .body) private var textScale = 1.0
  @Environment(\.dynamicTypeSize) private var typeSize
  @State private var width: CGFloat
  @State private var viewport: ClosedRange<CGFloat> = 0...2000
  @State private var wanted = GridWantedTracker<AssetRef>()

  init(
    vm: BrowseViewModel, sessions: [AssetRef.ID: EditSession], assets: [AssetRef],
    cells: PhotoGrid<AssetRef>, isInspecting: Bool
  ) {
    self.vm = vm
    self.sessions = sessions
    self.assets = assets
    self.cells = cells
    self.isInspecting = isInspecting
    _width = State(initialValue: vm.lastGridWidth ?? 0)
  }

  private var gap: CGFloat { style == .phone ? TransitTokens.space[0] : 2 }
  private static let wideGutter: CGFloat = 192
  private static let slimGutter: CGFloat = 136
  /// Content width, margins left out, from which the gutter has its full width.
  private static let wide: CGFloat = 1063 - 2 * BrowseHead.margin
  /// Scrolling redraws only when the viewport crosses one of these steps.
  private static let step: CGFloat = 256

  private static func lineHeight(for size: BrowseArrangement.TileSize) -> CGFloat {
    switch size {
    case .small: TransitTokens.space[6] * 3
    case .medium: TransitTokens.space[7] * 3
    case .large: TransitTokens.space[8] * 3
    }
  }

  /// The gutter's names have a fixed height, so very large type on a phone
  /// takes the heading that grows.
  private var hasGutter: Bool {
    width >= BrowseHead.narrow - 2 * BrowseHead.margin
      && !(style == .phone && typeSize.isAccessibilitySize)
  }

  private var metrics: BrowseGridMetrics {
    let label =
      TransitTokens.Typography.displayS.lineHeight + TransitTokens.space[0]
      + TransitTokens.Typography.caption.lineHeight + TransitTokens.space[2]
    let heading: BrowseGridMetrics.Heading =
      hasGutter && vm.arrangement.grouping == .day
      ? .gutter(
        width: width >= Self.wide ? Self.wideGutter : Self.slimGutter,
        above: TransitTokens.space[4], label: label)
      : .bar(
        height: style == .phone
          ? BrowsePhoneHeading.height(scale: textScale, stacks: typeSize.isAccessibilitySize)
          : TransitTokens.target + TransitTokens.space[2])
    return BrowseGridMetrics(
      width: width, target: Self.lineHeight(for: vm.arrangement.size ?? standardSize),
      gap: gap, heading: heading)
  }

  var body: some View {
    Group {
      if width > 0 {
        placedGrid
      } else {
        Color.clear.frame(height: 1)
      }
    }
    .frame(minWidth: 0, maxWidth: .infinity, alignment: .topLeading)
    .onGeometryChange(for: CGFloat.self) {
      $0.size.width
    } action: {
      width = $0
    }
    .onGeometryChange(for: ClosedRange<CGFloat>.self) { proxy in
      guard let seen = proxy.bounds(of: .scrollView) else { return 0...2000 }
      let top = (seen.minY / Self.step).rounded(.down) * Self.step
      let bottom = (seen.maxY / Self.step).rounded(.up) * Self.step
      return top...max(top, bottom)
    } action: {
      viewport = $0
    }
    .onDisappear { wanted.gridDisappeared() }
    #if os(macOS)
      .modifier(MacGridDragHost(isEnabled: cells.dragPayload != nil))
    #endif
  }

  private var placedGrid: some View {
    let metrics = metrics
    let layout = vm.gridLayout(assets, sessions: sessions, metrics: metrics)
    let sections = vm.arrangedSections(assets, sessions: sessions)
    let near = (viewport.lowerBound - 2 * Self.step)...(viewport.upperBound + 2 * Self.step)
    let shown = layout.shown(in: near, keeping: vm.selectedID)
    return PlacedLayout(size: CGSize(width: width, height: layout.height)) {
      ForEach(shown.headings) { heading in
        sectionHeading(sections[heading.section], metrics: metrics)
          .accessibilitySortPriority(0.5 - heading.frame.minY)
          .layoutValue(key: PlacedFrame.self, value: heading.frame)
      }
      ForEach(shown.photos) { photo in
        PhotoGridCell(element: photo.asset, grid: cells, wanted: wanted, aspect: photo.aspect)
          .opacity(isIdle ? TransitTokens.ink3 : 1)
          .overlay {
            if isInspecting, vm.selectedID == photo.id {
              Rectangle().strokeBorder(MuiTokens.marker, lineWidth: 2).allowsHitTesting(false)
            }
          }
          .accessibilitySortPriority(-photo.frame.minY)
          .layoutValue(key: PlacedFrame.self, value: photo.frame)
      }
    }
    .accessibilityElement(children: .contain)
  }

  @ViewBuilder
  private func sectionHeading(
    _ section: BrowseSection, metrics: BrowseGridMetrics
  ) -> some View {
    let isFolded = vm.foldedSections.contains(section.id)
    if case .gutter = metrics.heading, let day = section.day {
      BrowseDayLabel(section: section, day: day, isFolded: isFolded) {
        vm.toggleSection(section.id)
      }
    } else if style == .phone {
      BrowsePhoneHeading(section: section, isFolded: isFolded) { vm.toggleSection(section.id) }
    } else {
      BrowseSectionHeader(section: section, isFolded: isFolded) { vm.toggleSection(section.id) }
    }
  }
}

/// "sat 7" in Light over "March · 4 · 1 pick"; a click folds the day.
struct BrowseDayLabel: View {
  let section: BrowseSection
  let day: BrowseDayName
  let isFolded: Bool
  let toggle: () -> Void

  var body: some View {
    let big = TransitTokens.Typography.displayS
    Button(action: toggle) {
      VStack(alignment: .leading, spacing: TransitTokens.space[0]) {
        Text(day.day)
          .font(MuiTokens.transitFont(big))
          .tracking(big.tracking * big.size)
          .foregroundStyle(MuiTokens.textMain)
          .minimumScaleFactor(0.6)
          .frame(height: big.lineHeight)
        Text(section.gutterDetail)
          .font(MuiTokens.transitFont(TransitTokens.Typography.caption))
          .foregroundStyle(MuiTokens.textMuted)
      }
      .lineLimit(1)
      .opacity(isFolded ? TransitTokens.ink3 : 1)
      .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
      .padding(.trailing, TransitTokens.space[3])
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel("\(section.title), \(section.detail)")
    .accessibilityValue(isFolded ? "Folded" : "Open")
    .accessibilityHint(isFolded ? "Shows these photos" : "Hides these photos")
    .accessibilityAddTraits(.isHeader)
    .accessibilityIdentifier("browse-section-\(section.id)")
  }
}

/// The phone's heading over a day or camera: its name in Light, and beside it
/// what it holds. A tap folds it. Very large type puts the two on lines of
/// their own.
struct BrowsePhoneHeading: View {
  let section: BrowseSection
  let isFolded: Bool
  let toggle: () -> Void
  @Environment(\.dynamicTypeSize) private var typeSize

  private static let above = TransitTokens.space[3] + TransitTokens.space[0]
  private static let below = TransitTokens.space[1]

  static func height(scale: CGFloat, stacks: Bool) -> CGFloat {
    let name = TransitTokens.Typography.title.lineHeight * scale
    let detail = stacks ? TransitTokens.Typography.callout.lineHeight * scale : 0
    return (above + name + detail + below).rounded(.up)
  }

  var body: some View {
    let big = TransitTokens.Typography.title
    let layout =
      typeSize.isAccessibilitySize
      ? AnyLayout(VStackLayout(alignment: .leading, spacing: 0))
      : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: TransitTokens.space[2]))
    Button(action: toggle) {
      layout {
        Text(section.day?.day ?? section.title)
          .font(MuiTokens.transitFont(big))
          .tracking(big.tracking * big.size)
          .foregroundStyle(MuiTokens.textMain)
          .minimumScaleFactor(0.7)
          .layoutPriority(1)
        Text(section.day == nil ? section.detail : section.gutterDetail)
          .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
          .foregroundStyle(MuiTokens.textMuted)
          .minimumScaleFactor(0.8)
      }
      .lineLimit(1)
      .opacity(isFolded ? TransitTokens.ink3 : 1)
      .padding(.bottom, Self.below)
      .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomLeading)
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel("\(section.title), \(section.detail)")
    .accessibilityValue(isFolded ? "Folded" : "Open")
    .accessibilityHint(isFolded ? "Shows these photos" : "Hides these photos")
    .accessibilityAddTraits(.isHeader)
    .accessibilityIdentifier("browse-section-\(section.id)")
  }
}

package struct PlacedFrame: LayoutValueKey {
  package static let defaultValue = CGRect.zero
}

/// Puts each view at the frame it carries, as real layout frames, so the
/// scroll view can scroll to them.
package struct PlacedLayout: Layout {
  let size: CGSize

  package init(size: CGSize) { self.size = size }

  package func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ())
    -> CGSize
  {
    CGSize(width: proposal.width ?? size.width, height: size.height)
  }

  package func placeSubviews(
    in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()
  ) {
    for view in subviews {
      let frame = view[PlacedFrame.self]
      view.place(
        at: CGPoint(x: bounds.minX + frame.minX, y: bounds.minY + frame.minY),
        proposal: ProposedViewSize(frame.size))
    }
  }
}
