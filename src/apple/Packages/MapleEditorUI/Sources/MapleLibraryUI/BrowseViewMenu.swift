import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

/// The title row's View menu from the Airport browse design (#6699): how
/// tiles fill, how photos fold, what orders them and how big they are, kept
/// for the folder named at the foot. The current choice carries a maple dot.
struct BrowseViewMenu: View {
  let vm: BrowseViewModel
  let displayMode: Binding<GridDisplayMode>
  let placeName: String

  var body: some View {
    let arrangement = vm.arrangement
    VStack(alignment: .leading, spacing: 0) {
      heading("Tiles")
      row("Fill the tile", id: "fill", isCurrent: displayMode.wrappedValue == .fill) {
        displayMode.wrappedValue = .fill
      }
      row("Fit inside the tile", id: "fit", isCurrent: displayMode.wrappedValue == .fit) {
        displayMode.wrappedValue = .fit
      }
      if vm.arrangesGrid { arrangementRows(arrangement) }
      divider
      heading("Size")
      ForEach(BrowseArrangement.TileSize.allCases, id: \.self) { size in
        row(
          Self.name(of: size), id: "size-\(size.rawValue)",
          isCurrent: arrangement.size == size
        ) { vm.setArrangement(arrangement.sized(size)) }
      }
      divider
      Text("Kept for \(placeName)")
        .font(MuiTokens.airportFont(AirportTokens.Typography.callout))
        .foregroundStyle(MuiTokens.textMuted)
        .padding(.horizontal, AirportTokens.space[3])
        .padding(.vertical, AirportTokens.space[1])
    }
    .padding(.vertical, AirportTokens.space[3])
    .frame(minWidth: AirportTokens.space[7] * 3 + AirportTokens.space[5])
    .background(MuiTokens.surface)
  }

  @ViewBuilder
  private func arrangementRows(_ arrangement: BrowseArrangement) -> some View {
    divider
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
      .padding(.vertical, AirportTokens.space[1])
      .padding(.horizontal, AirportTokens.space[3])
  }

  private func heading(_ text: String) -> some View {
    Text(text.uppercased())
      .font(MuiTokens.airportFont(AirportTokens.Typography.caps))
      .tracking(AirportTokens.Typography.caps.tracking * AirportTokens.Typography.caps.size)
      .foregroundStyle(MuiTokens.textMuted)
      .lineLimit(1)
      .padding(.horizontal, AirportTokens.space[3])
      .padding(.vertical, AirportTokens.space[1])
      .accessibilityAddTraits(.isHeader)
  }

  private func row(
    _ name: String, id: String, isCurrent: Bool, trailing: String? = nil,
    action: @escaping () -> Void
  ) -> some View {
    Button(action: action) {
      HStack {
        Text(name)
          .font(MuiTokens.airportFont(AirportTokens.Typography.body))
          .fontWeight(isCurrent ? .bold : .regular)
          .foregroundStyle(MuiTokens.textMain)
        Spacer(minLength: AirportTokens.space[4])
        if let trailing {
          Text(trailing)
            .font(MuiTokens.airportFont(AirportTokens.Typography.callout))
            .foregroundStyle(MuiTokens.textMuted)
        }
        Circle().fill(isCurrent ? MuiTokens.marker : .clear)
          .frame(width: AirportTokens.space[1] - 2, height: AirportTokens.space[1] - 2)
      }
      .padding(.horizontal, AirportTokens.space[3])
      .frame(minHeight: AirportTokens.target)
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
