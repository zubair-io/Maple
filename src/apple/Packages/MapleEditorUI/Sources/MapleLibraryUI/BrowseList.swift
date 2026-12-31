import MapleCanvasUI
import MapleEditModel
import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

/// The Transit browse design's List (#6742): one row per photo under the
/// same day or camera headers as the grid, with the columns the folder
/// chose (#6743) under sticky headers that sort.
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
  /// Width measured on the List itself, not via an outer GeometryReader:
  /// the List lives inside a ScrollView and must keep full content height.
  @State private var measuredWidth: CGFloat = .infinity

  var body: some View {
    // Later columns drop first as the width shrinks; Name and About
    // stay longest. Only the visible set is drawn, and only that set
    // is prefetched for, so narrowing also stops work for hidden
    // columns.
    let visibleColumns = BrowseColumn.name.visibleColumns(
      in: vm.listColumns, width: measuredWidth)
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
                  vm: vm, asset: asset, source: vm.currentSource, columns: visibleColumns,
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
          BrowseListHeader(vm: vm, visibleColumns: visibleColumns)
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
      // Measure only the width, after layout, so the ScrollView's
      // full-height LazyVStack is untouched.
      .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { measuredWidth = $0 }
      #if os(macOS)
        .modifier(MacGridDragHost(isEnabled: dragPayload != nil))
      #endif
  }
}

/// One photo's row. Its inputs are values, so a selection change redraws
/// only the rows whose state changed.
private struct BrowseListRowView: View {
  let vm: BrowseViewModel
  let asset: AssetRef
  let source: (any ImageSource)?
  let columns: [BrowseColumn]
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
    let quiet = row.flag == .reject ? TransitTokens.ink4 : (hidden ? 0.4 : 1)
    BrowseListColumns(weights: columns.map(\.layoutWeight)) {
      PhotoThumbnailCell(
        item: PhotoGridItem(local: asset, source: source, overlays: .init()),
        provider: provider, displayMode: .fill,
        onLoad: { await onLoad?(asset) }, aspect: 56 / 40
      )
      .frame(width: 56, height: 40)
      .opacity(quiet)
      .accessibilityHidden(true)
      ForEach(columns, id: \.self) { column in
        columnView(column, quiet: quiet)
      }
    }
    .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
    .lineLimit(1)
    .padding(.horizontal, TransitTokens.space[1])
    .padding(.vertical, TransitTokens.space[0])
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
    // EXIF facts for the visible metadata columns are loaded here, off
    // the draw path: a task runs after the row is drawn and calls
    // `vm.loadListingExif(asset)`, which reads the file off the main
    // actor and publishes into the cached `row` values `columnView`
    // only reads. The task re-runs when the visible column set changes
    // (e.g. a resize brings a metadata column back), and not on every
    // redraw. `onLoad` stays only for the thumbnail cell below.
    .task(id: columns) {
      guard Self.needsPrefetch(columns) else { return }
      await vm.loadListingExif(asset)
    }
  }

  /// Whether any visible column reads EXIF that may not be prefetched
  /// yet. Size and Taken come from `listingFileFacts`, which the
  /// listing load already reads, so only the five EXIF columns warrant
  /// a `loadListingExif` call.
  private static func needsPrefetch(_ columns: [BrowseColumn]) -> Bool {
    columns.contains { column in
      switch column {
      case .camera, .lens, .iso, .aperture, .shutter:
        true
      case .name, .kind, .about, .changed, .rating, .flag, .label, .size, .taken:
        false
      }
    }
  }

  /// One column's value, from the row's already-read facts only. A
  /// metadata-backed column with no prefetched value yet shows a dash.
  @ViewBuilder private func columnView(_ column: BrowseColumn, quiet: CGFloat) -> some View {
    switch column {
    case .name:
      Text(row.name)
        .foregroundStyle(MuiTokens.textMain.opacity(quiet))
        .overlay(alignment: .leading) { GridCellRenameCaption(asset: asset) }
    case .kind:
      Text(row.kind).foregroundStyle(MuiTokens.textMain)
    case .about:
      BrowseListAbout(row: row)
    case .changed:
      Text(row.changed.isEmpty ? "–" : row.changed)
        .foregroundStyle(row.changed.isEmpty ? MuiTokens.textMuted : MuiTokens.textMain)
        .accessibilityLabel(row.changed.isEmpty ? "Not edited" : "Changed \(row.changed)")
    case .rating:
      if row.stars > 0 {
        HStack(spacing: TransitTokens.space[0]) {
          MuiIcon(name: "star", size: .xs).foregroundStyle(MuiTokens.textMain)
            .accessibilityHidden(true)
          Text("\(row.stars)").foregroundStyle(MuiTokens.textMain)
            .accessibilityLabel("\(row.stars) \(row.stars == 1 ? "star" : "stars")")
        }
      } else {
        Text("–").foregroundStyle(MuiTokens.textMuted)
      }
    case .flag:
      Text(row.flag == .pick ? "Pick" : (row.flag == .reject ? "Rejected" : "–"))
        .foregroundStyle(row.flag == .none ? MuiTokens.textMuted : MuiTokens.textMain)
    case .label:
      Text(row.label ?? "–")
        .foregroundStyle(row.label == nil ? MuiTokens.textMuted : MuiTokens.textMain)
    case .camera, .lens:
      let value = column == .camera ? row.camera : row.lens
      Text(value ?? "–")
        .foregroundStyle(value == nil ? MuiTokens.textMuted : MuiTokens.textMain)
    case .iso:
      Text(row.iso.map { "ISO \($0)" } ?? "–")
        .foregroundStyle(row.iso == nil ? MuiTokens.textMuted : MuiTokens.textMain)
    case .aperture:
      Text(row.aperture.map { "f/\(Self.apertureNumber($0))" } ?? "–")
        .foregroundStyle(row.aperture == nil ? MuiTokens.textMuted : MuiTokens.textMain)
    case .shutter:
      Text(row.shutter ?? "–")
        .foregroundStyle(row.shutter == nil ? MuiTokens.textMuted : MuiTokens.textMain)
    case .size:
      Text(row.sizeBytes.map(BrowseColumn.formattedSize) ?? "–")
        .foregroundStyle(row.sizeBytes == nil ? MuiTokens.textMuted : MuiTokens.textMain)
    case .taken:
      Text(row.taken?.formatted(.dateTime.day().month(.abbreviated).year()) ?? "–")
        .foregroundStyle(row.taken == nil ? MuiTokens.textMuted : MuiTokens.textMain)
    }
  }

  private static func apertureNumber(_ value: Double) -> String {
    value == value.rounded() ? String(Int(value)) : String(value)
  }
}

/// The About column: the flag, the stars and whether the photo is edited,
/// or "Not rated" in quiet ink when it has none of them.
private struct BrowseListAbout: View {
  let row: BrowseListRow

  var body: some View {
    HStack(spacing: TransitTokens.space[0]) {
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
          HStack(spacing: TransitTokens.space[1] - 2) {
            Circle().fill(MuiTokens.warn)
              .frame(width: TransitTokens.space[1] - 1, height: TransitTokens.space[1] - 1)
              .accessibilityHidden(true)
            Text("Edited").foregroundStyle(MuiTokens.textMuted)
          }
        }
      }
    }
  }

  private var separator: some View {
    Text("·").foregroundStyle(MuiTokens.textMain.opacity(TransitTokens.ink4))
      .accessibilityHidden(true)
  }
}

/// The sticky column headings, one per chosen column; sortable ones
/// carry the current sort's arrow.
private struct BrowseListHeader: View {
  let vm: BrowseViewModel
  /// The width-filtered set, so the header aligns with the rows below.
  let visibleColumns: [BrowseColumn]

  var body: some View {
    HStack(spacing: TransitTokens.space[1]) {
      BrowseListColumns(weights: visibleColumns.map(\.layoutWeight)) {
        Color.clear.frame(width: 56, height: 1)
        ForEach(visibleColumns, id: \.self) { column in
          BrowseListHeading(vm: vm, name: column.title, sort: column.sort)
        }
      }
      .frame(maxWidth: .infinity)
    }
    .padding(.horizontal, TransitTokens.space[1])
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
    let label = HStack(spacing: TransitTokens.space[0]) {
      Text(name.uppercased())
        .font(MuiTokens.transitFont(TransitTokens.Typography.caps))
        .tracking(TransitTokens.Typography.caps.tracking * TransitTokens.Typography.caps.size)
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

/// Lays out a List row: the thumbnail at its own width, then the chosen
/// columns sharing the rest by their `BrowseColumn.layoutWeight`, with
/// the design's 16 pt between columns.
private struct BrowseListColumns: Layout {
  let weights: [CGFloat]
  private static let gap = TransitTokens.space[3]

  func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
    let height = subviews.map { $0.sizeThatFits(.unspecified).height }.max() ?? 0
    return CGSize(width: proposal.width ?? 0, height: height)
  }

  func placeSubviews(
    in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()
  ) {
    guard subviews.count == weights.count + 1 else { return }
    let lead = subviews[0].sizeThatFits(.unspecified).width
    let flexible = max(
      0, bounds.width - lead - Self.gap * CGFloat(subviews.count - 1))
    let total = weights.reduce(0, +)
    let widths = [lead] + weights.map { total > 0 ? flexible * $0 / total : 0 }
    _ = zip(subviews, widths).reduce(bounds.minX) { x, column in
      let (view, width) = column
      view.place(
        at: CGPoint(x: x, y: bounds.midY), anchor: .leading,
        proposal: ProposedViewSize(width: width, height: bounds.height))
      return x + width + Self.gap
    }
  }
}
