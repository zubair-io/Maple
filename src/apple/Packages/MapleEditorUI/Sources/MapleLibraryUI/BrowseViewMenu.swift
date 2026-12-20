import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

/// The title row's View menu from the Transit browse design (#6699): Grid
/// or List (#6742), how tiles fill, how photos fold, what orders them and
/// how big tiles are, kept for the folder named at the foot. The current
/// choice carries a maple dot.
struct BrowseViewMenu: View {
  let vm: BrowseViewModel
  let displayMode: Binding<GridDisplayMode>
  let placeName: String

  var body: some View {
    let arrangement = vm.arrangement
    let isList = vm.arrangesGrid && arrangement.layout == .list
    VStack(alignment: .leading, spacing: 0) {
      if vm.arrangesGrid {
        heading("View")
        row("Grid", id: "layout-grid", icon: "grid_view", isCurrent: !isList) {
          vm.setArrangement(arrangement.laidOut(as: .grid))
        }
        row("List", id: "layout-list", icon: "view_list", isCurrent: isList) {
          vm.setArrangement(arrangement.laidOut(as: .list))
        }
        divider
      }
      if !isList {
        heading("Tiles")
        row("Fill the tile", id: "fill", isCurrent: displayMode.wrappedValue == .fill) {
          displayMode.wrappedValue = .fill
        }
        row("Fit inside the tile", id: "fit", isCurrent: displayMode.wrappedValue == .fit) {
          displayMode.wrappedValue = .fit
        }
      }
      if vm.arrangesGrid { arrangementRows(arrangement, first: isList) }
      if !isList {
        divider
        heading("Size")
        ForEach(BrowseArrangement.TileSize.allCases, id: \.self) { size in
          row(
            Self.name(of: size), id: "size-\(size.rawValue)",
            isCurrent: arrangement.size == size
          ) { vm.setArrangement(arrangement.sized(size)) }
        }
      }
      divider
      Text("Kept for \(placeName)")
        .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
        .foregroundStyle(MuiTokens.textMuted)
        .padding(.horizontal, TransitTokens.space[3])
        .padding(.vertical, TransitTokens.space[1])
    }
    .padding(.vertical, TransitTokens.space[3])
    .frame(minWidth: TransitTokens.space[7] * 3 + TransitTokens.space[5])
    .background(MuiTokens.surface)
  }

  @ViewBuilder
  private func arrangementRows(_ arrangement: BrowseArrangement, first: Bool) -> some View {
    if !first { divider }
    heading("Group by")
    ForEach(BrowseArrangement.Grouping.allCases, id: \.self) { grouping in
      row(
        Self.name(of: grouping), id: "group-\(grouping.rawValue)",
        isCurrent: arrangement.grouping == grouping
      ) { vm.setArrangement(arrangement.grouping(by: grouping)) }
    }
    divider
    heading("Sort by")
    ForEach(BrowseArrangement.Sort.allCases, id: \.self) { sort in
      row(
        Self.name(of: sort), id: "sort-\(sort.rawValue)",
        isCurrent: arrangement.sort == sort,
        trailing: arrangement.sort == sort ? (arrangement.ascending ? "Up" : "Down") : nil
      ) { vm.setArrangement(arrangement.sorting(by: sort)) }
    }
  }

  private var divider: some View {
    Rectangle().fill(MuiTokens.border).frame(height: 1)
      .padding(.vertical, TransitTokens.space[1])
      .padding(.horizontal, TransitTokens.space[3])
  }

  private func heading(_ text: String) -> some View {
    Text(text.uppercased())
      .font(MuiTokens.transitFont(TransitTokens.Typography.caps))
      .tracking(TransitTokens.Typography.caps.tracking * TransitTokens.Typography.caps.size)
      .foregroundStyle(MuiTokens.textMuted)
      .lineLimit(1)
      .padding(.horizontal, TransitTokens.space[3])
      .padding(.vertical, TransitTokens.space[1])
      .accessibilityAddTraits(.isHeader)
  }

  private func row(
    _ name: String, id: String, icon: String? = nil, isCurrent: Bool, trailing: String? = nil,
    action: @escaping () -> Void
  ) -> some View {
    Button(action: action) {
      HStack {
        if let icon {
          MuiIcon(name: icon, size: .sm)
            .foregroundStyle(MuiTokens.textMain.opacity(TransitTokens.ink2))
            .accessibilityHidden(true)
        }
        Text(name)
          .font(MuiTokens.transitFont(TransitTokens.Typography.body))
          .fontWeight(isCurrent ? .bold : .regular)
          .foregroundStyle(MuiTokens.textMain)
        Spacer(minLength: TransitTokens.space[4])
        if let trailing {
          Text(trailing)
            .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
            .foregroundStyle(MuiTokens.textMuted)
        }
        Circle().fill(isCurrent ? MuiTokens.marker : .clear)
          .frame(width: TransitTokens.space[1] - 2, height: TransitTokens.space[1] - 2)
      }
      .padding(.horizontal, TransitTokens.space[3])
      .frame(minHeight: TransitTokens.target)
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel(trailing.map { "\(name), \($0)" } ?? name)
    .accessibilityAddTraits(isCurrent ? .isSelected : [])
    .accessibilityIdentifier("browse-view-\(id)")
  }

  private static func name(of grouping: BrowseArrangement.Grouping) -> String {
    switch grouping {
    case .day: "Day"
    case .camera: "Camera"
    case .nothing: "Nothing"
    }
  }

  private static func name(of sort: BrowseArrangement.Sort) -> String {
    switch sort {
    case .captured: "Capture time"
    case .name: "Name"
    case .rating: "Rating"
    case .size: "Size"
    case .changed: "Changed"
    }
  }

  private static func name(of size: BrowseArrangement.TileSize) -> String {
    switch size {
    case .small: "Small"
    case .medium: "Medium"
    case .large: "Large"
    }
  }
}
