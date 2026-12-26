import MapleDJI
import MapleLibraryUI
import MapleTheme
import MapleUI
import SwiftUI

/// The drone itself: its name, the way to it, and then its photos browsed
/// like a folder.
struct DroneImportPanel: View {
  let model: DroneImportModel
  let isPhone: Bool
  @State private var width: CGFloat = 0
  @State private var height: CGFloat = 0

  private var session: DJIDroneSession { model.session }
  private var margin: CGFloat {
    isPhone || width < BrowseHead.narrow
      ? BrowseHeaderModel.Style.phone.margin : BrowseHead.margin
  }

  private var topInset: CGFloat { TransitTokens.space[isPhone ? 2 : 3] }

  /// Whether the photos are on screen, or only the way to them.
  private var showsPhotos: Bool {
    switch session.phase {
    case .browsing, .lost, .copying, .stopped, .done: true
    default: false
    }
  }

  var body: some View {
    ScrollView {
      if showsPhotos { photos } else { connecting }
    }
    .scrollBounceBehavior(.basedOnSize)
    .background(MuiTokens.bg)
    .overlay(alignment: .top) {
      // Keeps what scrolls away from under the clock.
      Color.clear.frame(height: 0).background(MuiTokens.bg, ignoresSafeAreaEdges: .top)
    }
    .overlay(alignment: .topTrailing) {
      DroneCloseButton(action: model.hooks.onClose)
        .padding(.top, topInset)
        .padding(.trailing, margin - DroneCloseButton.inset)
        .accessibilitySortPriority(1)
    }
    .safeAreaInset(edge: .bottom, spacing: 0) {
      if let bar = model.bar {
        DroneImportBar(model: model, bar: bar, isWide: width >= BrowseHead.narrow)
          .padding(.horizontal, margin)
          .padding(.bottom, TransitTokens.space[3])
      }
    }
    .onGeometryChange(for: CGSize.self) {
      $0.size
    } action: {
      width = $0.width
      height = $0.height
    }
    .task { model.start() }
    .onChange(of: session.contents.hasReadPhotos, initial: true) { model.settleShelf() }
    .onChange(of: session.phase) { _, phase in
      if phase == .browsing { model.measureRoom() }
      AccessibilityNotification.Announcement("\(model.title). \(model.meta)").post()
    }
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("drone-panel")
  }

  private var connecting: some View {
    VStack(alignment: .leading, spacing: 0) {
      head
      Spacer(minLength: TransitTokens.space[5])
      DroneConnecting(model: model)
      Spacer(minLength: TransitTokens.space[5])
      Spacer(minLength: 0)
    }
    .padding(.horizontal, margin)
    .frame(minHeight: height, alignment: .top)
    .frame(maxWidth: .infinity, alignment: .leading)
  }

  private var photos: some View {
    let inside = max(0, width - 2 * margin)
    let hasGutter = DroneGridLayout.hasGutter(width: inside)
    return LazyVStack(alignment: .leading, spacing: DroneGridLayout.gap(isPhone: isPhone)) {
      VStack(alignment: .leading, spacing: TransitTokens.space[4]) {
        head
        DroneStatus(model: model)
      }
      ForEach(model.rows(width: inside, isPhone: isPhone)) { row in
        DroneGridLine(model: model, row: row, hasGutter: hasGutter, isPhone: isPhone)
      }
      Color.clear.frame(height: TransitTokens.space[4])
    }
    .padding(.horizontal, margin)
  }

  private var head: some View {
    let role = TransitTokens.Typography.displayS
    return VStack(alignment: .leading, spacing: TransitTokens.space[3]) {
      VStack(alignment: .leading, spacing: TransitTokens.space[0]) {
        Text(model.title)
          .font(MuiTokens.transitFont(role, relativeTo: .largeTitle))
          .tracking(role.tracking * role.size)
          .foregroundStyle(MuiTokens.textMain)
          .lineLimit(2)
          .minimumScaleFactor(0.6)
          .accessibilityAddTraits(.isHeader)
          .accessibilityIdentifier("drone-title")
          .padding(.trailing, TransitTokens.target)
        Text(model.meta)
          .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
          .foregroundStyle(MuiTokens.textMuted)
          .fixedSize(horizontal: false, vertical: true)
          .accessibilityIdentifier("drone-meta")
      }
      if session.phase == .browsing {
        VStack(alignment: .leading, spacing: TransitTokens.space[2]) {
          DroneSwitch(
            choices: [.internal, .microSD, .ssd], current: session.storage,
            name: DroneImportModel.name(of:),
            spoken: { "\(DroneImportModel.name(of: $0)) storage" },
            id: "storage"
          ) { model.open($0) }
          DroneActions {
            if model.hasBothShelves {
              DroneSwitch(
                choices: DroneImportModel.Shelf.allCases, current: model.shelf, name: \.rawValue,
                spoken: \.rawValue, id: "shelf"
              ) { model.open($0) }
            }
            if !model.shown.isEmpty {
              // Always there, so that choosing the last one moves nothing.
              BrowsePill("Select all new", id: "drone-select-all") { model.chooseAllNew() }
                .disabled(!model.hasNewToChoose)
            }
          }
        }
      }
      if let stop = DroneRouteStop.current(in: session.phase),
        session.phase != .browsing || model.isReading
      {
        DroneRouteLine(current: stop)
      }
    }
    .padding(.top, topInset)
  }
}

/// Stays put while the photos scroll under it.
private struct DroneCloseButton: View {
  let action: () -> Void
  private static let disc = TransitTokens.space[5] + TransitTokens.space[0]
  /// The disc stands this far inside its touch target.
  static let inset = (TransitTokens.target - disc) / 2

  var body: some View {
    Button(action: action) {
      MuiIcon(name: "close", size: .sm, color: MuiTokens.textMain)
        .frame(width: Self.disc, height: Self.disc)
        .background { Circle().fill(MuiTokens.surfaceHover) }
        .frame(width: TransitTokens.target, height: TransitTokens.target)
        .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel("Close")
    .accessibilityIdentifier("drone-close")
  }
}

/// A few words of which one is current.
private struct DroneSwitch<Choice: Hashable>: View {
  let choices: [Choice]
  let current: Choice
  let name: (Choice) -> String
  let spoken: (Choice) -> String
  let id: String
  let open: (Choice) -> Void

  var body: some View {
    HStack(spacing: TransitTokens.space[1]) {
      ForEach(choices, id: \.self) { place in
        let isCurrent = place == current
        Button {
          open(place)
        } label: {
          Text(name(place))
            .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
            .fontWeight(isCurrent ? .bold : nil)
            .foregroundStyle(isCurrent ? MuiTokens.textMain : MuiTokens.textMuted)
            .lineLimit(1)
            .fixedSize()
            .padding(.horizontal, TransitTokens.space[1])
            .frame(minWidth: TransitTokens.target, minHeight: TransitTokens.target)
            .overlay(alignment: .bottom) {
              if isCurrent { Rectangle().fill(MuiTokens.active).frame(height: 2) }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(spoken(place))
        .accessibilityAddTraits(isCurrent ? .isSelected : [])
        .accessibilityIdentifier("drone-\(id)-\(name(place))")
      }
    }
    .dynamicTypeSize(...DynamicTypeSize.accessibility1)
  }
}
