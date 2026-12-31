import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

/// One command More offers for the checked photos.
struct BrowseMenuRow: Identifiable {
  let id: String
  let name: String
  var isEnabled = true
  let action: () -> Void
}

/// The head's More menu (#6699, #6791): Add's rows, Inspect, then how photos
/// lie, fold and sort and how big they are, kept for the folder named under
/// them, and Settings. The current choice carries a maple dot.
struct BrowseMoreMenu: View {
  @Environment(\.standardTileSize) private var standardSize
  let vm: BrowseViewModel
  let model: BrowseHeaderModel
  let isInspecting: Binding<Bool>?
  var selectionRows: [BrowseMenuRow] = []
  let nameNewFolder: () -> Void
  /// Closes the menu; the action runs once it is gone, since a sheet or
  /// alert can't open over it.
  let close: ((() -> Void)?) -> Void

  var body: some View {
    rows
      .scrollsAsMenu(upTo: 560)
      .frame(width: TransitTokens.space[7] * 3 + TransitTokens.space[8])
      .background(MuiTokens.surface)
      .accessibilityElement(children: .contain)
      .accessibilityIdentifier("browse-more-rows")
  }

  private var showsList: Bool {
    #if os(macOS)
      vm.arrangesGrid
    #else
      false
    #endif
  }

  /// The phone lays photos with no shape of their own out in plain columns,
  /// which a pinch resizes, so there is nothing to group or size.
  private var placesPhotos: Bool {
    vm.arrangesGrid && (model.style == .pane || vm.knowsShapes)
  }

  @ViewBuilder private var commands: some View {
    if vm.isSelecting, !selectionRows.isEmpty {
      heading("Selected photos")
      ForEach(selectionRows) { item in
        row(item.name, id: item.id, isEnabled: item.isEnabled, action: { close(item.action) })
      }
      divider
    }
    if let onAddFolder = model.onAddFolder {
      row("Add a Folder to Maple…", id: "add-folder", action: { close(onAddFolder) })
    }
    if model.onNewFolder != nil, vm.currentFolderURL != nil {
      row("New Folder", id: "new-folder", action: { close(nameNewFolder) })
    }
    if let isInspecting {
      row("Inspect", id: "inspect", isCurrent: isInspecting.wrappedValue) {
        isInspecting.wrappedValue.toggle()
        close(nil)
      }
      divider
    } else if model.onAddFolder != nil || model.onNewFolder != nil {
      divider
    }
  }

  @ViewBuilder private var rows: some View {
    let arrangement = vm.arrangement
    let isList = showsList && arrangement.layout == .list
    VStack(alignment: .leading, spacing: 0) {
      commands
      if showsList {
        heading("View")
        row("Grid", id: "layout-grid", icon: "grid_view", isCurrent: !isList) {
          vm.setArrangement(arrangement.laidOut(as: .grid))
        }
        row("List", id: "layout-list", icon: "view_list", isCurrent: isList) {
          vm.setArrangement(arrangement.laidOut(as: .list))
        }
        if isList {
          Menu("Columns") {
            ForEach(BrowseColumn.allCases, id: \.self) { column in
              Toggle(
                column.title,
                isOn: Binding(
                  get: { vm.listColumns.contains(column) },
                  set: { _ in vm.toggleListColumn(column) }
                )
              )
              .disabled(column.isPinned)
            }
            if vm.listColumns != BrowseColumn.defaults {
              Divider()
              Button("Reset to Defaults") {
                vm.resetListColumns()
              }
            }
          }
          .accessibilityIdentifier("browse-view-columns")
        }
        divider
      }
      if vm.arrangesGrid {
        arrangementRows(arrangement)
      }
      if !vm.knowsShapes, !isList, let displayMode = model.displayMode {
        heading("Tiles")
        row("Fill the tile", id: "fill", isCurrent: displayMode.wrappedValue == .fill) {
          displayMode.wrappedValue = .fill
        }
        row("Fit inside the tile", id: "fit", isCurrent: displayMode.wrappedValue == .fit) {
          displayMode.wrappedValue = .fit
        }
      }
      if placesPhotos, !isList {
        divider
        heading("Size")
        ForEach(BrowseArrangement.TileSize.allCases, id: \.self) { size in
          row(
            Self.name(of: size), id: "size-\(size.rawValue)",
            isCurrent: (arrangement.size ?? standardSize) == size
          ) { vm.setArrangement(arrangement.sized(size)) }
        }
      }
      if vm.arrangesGrid {
        Text("Kept for \(model.title)")
          .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
          .foregroundStyle(MuiTokens.textMuted)
          .padding(.horizontal, TransitTokens.space[3])
          .padding(.vertical, TransitTokens.space[1])
      }
      if let onSettings = model.onSettings {
        divider
        row("Settings…", id: "settings", action: { close(onSettings) })
      }
    }
    .padding(.vertical, TransitTokens.space[3])
    .frame(maxWidth: .infinity, alignment: .leading)
  }

  @ViewBuilder
  private func arrangementRows(_ arrangement: BrowseArrangement) -> some View {
    if placesPhotos {
      heading("Group by")
      ForEach(BrowseArrangement.Grouping.allCases, id: \.self) { grouping in
        row(
          Self.name(of: grouping), id: "group-\(grouping.rawValue)",
          isCurrent: arrangement.grouping == grouping
        ) { vm.setArrangement(arrangement.grouping(by: grouping)) }
      }
      divider
    }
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
    _ name: String, id: String, icon: String? = nil, isCurrent: Bool = false,
    isEnabled: Bool = true, trailing: String? = nil,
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
          .foregroundStyle(MuiTokens.textMain.opacity(isEnabled ? 1 : TransitTokens.ink4))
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
    .disabled(!isEnabled)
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
