import MapleCanvasUI
import MapleEditModel
import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

/// The Airport browse design's List (#6742): one row per photo under the
/// same day or camera headers as the grid, with Name, Kind, About and
/// Changed columns under sticky headers that sort.
struct BrowseList: View {
  let vm: BrowseViewModel
  let sections: [BrowseSection]
  let sessions: [AssetRef.ID: EditSession]
  let provider: ThumbnailProvider
  /// A click: selects or opens, depending on the click count and mode.
  let onClick: (AssetRef) -> Void
  let onOpen: (AssetRef) -> Void
  var onLoad: ((AssetRef) async -> Void)? = nil
  var dragPayload: ((AssetRef) -> DraggedAssetPayload?)? = nil
  var contextMenu: ((AssetRef) -> AnyView?)? = nil

  /// A click focuses the List, so the arrow keys and Return reach the
  /// Browse key handlers above it.
  @FocusState private var isFocused: Bool

  var body: some View {
    LazyVStack(alignment: .leading, spacing: 0, pinnedViews: [.sectionHeaders]) {
      Section {
        ForEach(sections) { section in
          if !section.title.isEmpty {
            BrowseSectionHeader(
              section: section, isFolded: vm.foldedSections.contains(section.id)
            ) { vm.toggleSection(section.id) }
          }
          if !vm.foldedSections.contains(section.id) {
            ForEach(section.assets) { asset in
              BrowseListRowView(
                asset: asset, source: vm.currentSource,
                row: vm.listRow(for: asset, sessions: sessions),
                hidden: sessions[asset.id]?.culling.hidden ?? false,
                isCurrent: vm.selectedID == asset.id,
                isChecked: vm.isSelecting && vm.selectedIDs.contains(asset.id),
                provider: provider,
                onClick: { asset in
                  isFocused = true
                  onClick(asset)
                }, onOpen: onOpen, onLoad: onLoad,
                dragPayload: dragPayload?(asset), contextMenu: contextMenu?(asset))
            }
          }
        }
      } header: {
        BrowseListHeader(vm: vm)
      }
    }
    .accessibilityIdentifier("browse-list")
    .task(id: vm.openPhotosSaveKey(sessions)) {
      // Waits out the sidecar write's debounce before reading its date.
      try? await Task.sleep(for: .seconds(1))
      guard !Task.isCancelled else { return }
      await vm.refreshChangedDates(of: sessions.keys)
    }
    .focusable()
    .focusEffectDisabled()
    .focused($isFocused)
    #if os(macOS)
      .modifier(MacGridDragHost(isEnabled: dragPayload != nil))
    #endif
  }
}

/// One photo's row. Its inputs are values, so a selection change redraws
/// only the rows whose state changed.
private struct BrowseListRowView: View {
  let asset: AssetRef
  let source: (any ImageSource)?
  let row: BrowseListRow
  let hidden: Bool
  let isCurrent: Bool
  let isChecked: Bool
  let provider: ThumbnailProvider
  let onClick: (AssetRef) -> Void
  let onOpen: (AssetRef) -> Void
  let onLoad: ((AssetRef) async -> Void)?
  let dragPayload: DraggedAssetPayload?
  let contextMenu: AnyView?

  /// The sticky column header's height, kept clear when scrolling a row in.
  static let headerHeight: CGFloat = 36

  var body: some View {
    let quiet = row.flag == .reject ? AirportTokens.ink4 : (hidden ? 0.4 : 1)
    BrowseListColumns {
      PhotoThumbnailCell(
        item: PhotoGridItem(local: asset, source: source, overlays: .init()),
        provider: provider, displayMode: .fill,
        onLoad: { await onLoad?(asset) }, aspect: 56 / 40
      )
      .frame(width: 56, height: 40)
      .opacity(quiet)
      .accessibilityHidden(true)
      Text(row.name)
        .foregroundStyle(MuiTokens.textMain.opacity(quiet))
        .overlay(alignment: .leading) { GridCellRenameCaption(asset: asset) }
      Text(row.kind)
        .foregroundStyle(MuiTokens.textMain)
      BrowseListAbout(row: row)
      Text(row.changed.isEmpty ? "–" : row.changed)
        .foregroundStyle(row.changed.isEmpty ? MuiTokens.textMuted : MuiTokens.textMain)
        .accessibilityLabel(row.changed.isEmpty ? "Not edited" : "Changed \(row.changed)")
    }
    .font(MuiTokens.airportFont(AirportTokens.Typography.callout))
    .lineLimit(1)
    .padding(.horizontal, AirportTokens.space[1])
    .padding(.vertical, AirportTokens.space[0])
    .frame(minHeight: 52)
    .background(isChecked ? MuiTokens.primaryDim : .clear)
    .overlay {
      if isCurrent {
        Rectangle().strokeBorder(isChecked ? MuiTokens.marker : MuiTokens.textMain, lineWidth: 2)
      }
    }
    .overlay(alignment: .bottom) {
      Rectangle().fill(MuiTokens.border).frame(height: 1)
    }
    .contentShape(Rectangle())
    .onTapGesture { onClick(asset) }
    .modifier(
      DragPayloadModifier(
        id: asset.stableID ?? asset.id.uuidString, payload: dragPayload, thumbnail: nil)
    )
    .modifier(OptionalContextMenu(items: contextMenu))
    // Scrolling to the row brings this taller target in, so a row reached
    // going up lands below the sticky header instead of under it.
    .background {
      Color.clear.padding(.top, -Self.headerHeight).id(asset.id)
    }
    .accessibilityElement(children: .combine)
    .accessibilityAddTraits(.isButton)
    .accessibilityAddTraits(isChecked ? .isSelected : [])
    .accessibilityAction(named: "Open") { onOpen(asset) }
    .accessibilityIdentifier("browse-row-\(row.name)")
  }
}

/// The About column: the flag, the stars and whether the photo is edited,
/// or "Not rated" in quiet ink when it has none of them.
private struct BrowseListAbout: View {
  let row: BrowseListRow

  var body: some View {
    HStack(spacing: AirportTokens.space[0]) {
      if row.flag == .none, row.stars == 0, !row.edited {
        Text("Not rated").foregroundStyle(MuiTokens.textMuted)
      } else {
        if row.flag != .none {
          Text(row.flag == .pick ? "Pick" : "Rejected").foregroundStyle(MuiTokens.textMain)
        }
        if row.stars > 0 {
          if row.flag != .none { separator }
          MuiIcon(name: "star", size: .xs).foregroundStyle(MuiTokens.textMain)
            .accessibilityHidden(true)
          Text("\(row.stars)").foregroundStyle(MuiTokens.textMain)
            .accessibilityLabel("\(row.stars) \(row.stars == 1 ? "star" : "stars")")
        }
        if row.edited {
          if row.flag != .none || row.stars > 0 { separator }
          HStack(spacing: AirportTokens.space[1] - 2) {
            Circle().fill(MuiTokens.warn)
              .frame(width: AirportTokens.space[1] - 1, height: AirportTokens.space[1] - 1)
              .accessibilityHidden(true)
            Text("Edited").foregroundStyle(MuiTokens.textMuted)
          }
        }
      }
    }
  }

  private var separator: some View {
    Text("·").foregroundStyle(MuiTokens.textMain.opacity(AirportTokens.ink4))
      .accessibilityHidden(true)
  }
}

/// The sticky column headings; Name, About and Changed sort, and the
/// current sort carries an arrow.
private struct BrowseListHeader: View {
  let vm: BrowseViewModel

  var body: some View {
    BrowseListColumns {
      Color.clear.frame(width: 56, height: 1)
      BrowseListHeading(vm: vm, name: "Name", sort: .name)
      BrowseListHeading(vm: vm, name: "Kind", sort: nil)
      BrowseListHeading(vm: vm, name: "About", sort: .rating)
      BrowseListHeading(vm: vm, name: "Changed", sort: .changed)
    }
    .padding(.horizontal, AirportTokens.space[1])
    .frame(minHeight: BrowseListRowView.headerHeight)
    .background(MapleTokens.bg)
    .overlay(alignment: .bottom) {
      Rectangle().fill(MuiTokens.border).frame(height: 1)
    }
  }
}

/// One column heading in caps; a sortable one is a button that brightens
/// under the pointer.
private struct BrowseListHeading: View {
  let vm: BrowseViewModel
  let name: String
  let sort: BrowseArrangement.Sort?
  @State private var isHovered = false

  var body: some View {
    let arrangement = vm.arrangement
    let label = HStack(spacing: AirportTokens.space[0]) {
      Text(name.uppercased())
        .font(MuiTokens.airportFont(AirportTokens.Typography.caps))
        .tracking(AirportTokens.Typography.caps.tracking * AirportTokens.Typography.caps.size)
      if let sort, arrangement.sort == sort {
        MuiIcon(name: arrangement.ascending ? "arrow_upward" : "arrow_downward", size: .xs)
      }
    }
    .foregroundStyle(isHovered ? MuiTokens.textMain : MuiTokens.textMuted)
    .lineLimit(1)
    if let sort {
      Button {
        vm.setArrangement(arrangement.sorting(by: sort))
      } label: {
        label
      }
      .buttonStyle(.plain)
      .onHover { isHovered = $0 }
      .accessibilityLabel("Sort by \(name)")
      .accessibilityValue(
        arrangement.sort == sort ? (arrangement.ascending ? "Ascending" : "Descending") : ""
      )
      .accessibilityAddTraits(.isHeader)
      .accessibilityIdentifier("browse-list-sort-\(sort.rawValue)")
    } else {
      label.accessibilityAddTraits(.isHeader)
    }
  }
}

/// Lays out a List row: the thumbnail at its own width, Name, Kind and
/// About sharing the rest 2 : 1 : 1.5, and Changed at a fixed width, with
/// the design's 16 pt between columns.
private struct BrowseListColumns: Layout {
  private static let weights: [CGFloat] = [2, 1, 1.5]
  private static let changedWidth: CGFloat = 88
  private static let gap = AirportTokens.space[3]

  func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
    let height = subviews.map { $0.sizeThatFits(.unspecified).height }.max() ?? 0
    return CGSize(width: proposal.width ?? 0, height: height)
  }

  func placeSubviews(
    in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()
  ) {
    guard subviews.count == 5 else { return }
    let lead = subviews[0].sizeThatFits(.unspecified).width
    let flexible = max(
      0, bounds.width - lead - Self.changedWidth - Self.gap * CGFloat(subviews.count - 1))
    let total = Self.weights.reduce(0, +)
    let widths = [lead] + Self.weights.map { flexible * $0 / total } + [Self.changedWidth]
    _ = zip(subviews, widths).reduce(bounds.minX) { x, column in
      let (view, width) = column
      view.place(
        at: CGPoint(x: x, y: bounds.midY), anchor: .leading,
        proposal: ProposedViewSize(width: width, height: bounds.height))
      return x + width + Self.gap
    }
  }
}
