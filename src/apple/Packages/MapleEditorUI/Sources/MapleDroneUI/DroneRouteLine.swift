import MapleDJI
import MapleTheme
import MapleUI
import SwiftUI

/// The four stops on the way to the drone's photos.
enum DroneRouteStop: Int, CaseIterable {
  case find, approve, wifi, read

  var name: String {
    switch self {
    case .find: "Find"
    case .approve: "Approve"
    case .wifi: "Wi-Fi"
    case .read: "Read"
    }
  }

  static func current(in phase: DJIDroneSession.Phase) -> DroneRouteStop? {
    switch phase {
    case .finding: .find
    case .pairing, .approving, .notApproved: .approve
    case .joining, .joinYourself: .wifi
    case .browsing: .read
    case .lost, .copying, .stopped, .done: nil
    }
  }
}

struct DroneRouteLine: View {
  let current: DroneRouteStop
  @Environment(\.accessibilityReduceMotion) private var reduceMotion

  private static let dot = TransitTokens.space[3] + 2
  private static let maximum: CGFloat = 420

  var body: some View {
    HStack(alignment: .top, spacing: 0) {
      ForEach(DroneRouteStop.allCases, id: \.self) { stop in
        VStack(alignment: .leading, spacing: TransitTokens.space[1]) {
          HStack(spacing: 0) {
            mark(stop)
            if stop != .read {
              Rectangle()
                .fill(stop.rawValue < current.rawValue ? MuiTokens.textMuted : MuiTokens.border)
                .frame(height: 2)
            }
          }
          Text(stop.name)
            .font(MuiTokens.transitFont(TransitTokens.Typography.caption))
            .fontWeight(stop == current ? .bold : nil)
            .foregroundStyle(stop == current ? MuiTokens.textMain : MuiTokens.textMuted)
            .lineLimit(1)
            .fixedSize()
        }
        .frame(maxWidth: stop == .read ? nil : .infinity, alignment: .leading)
      }
    }
    .dynamicTypeSize(...DynamicTypeSize.accessibility1)
    .frame(maxWidth: Self.maximum, alignment: .leading)
    .animation(reduceMotion ? nil : .easeOut(duration: 0.22), value: current)
    .accessibilityElement(children: .ignore)
    .accessibilityLabel("Step \(current.rawValue + 1) of 4, \(current.name)")
    .accessibilityIdentifier("drone-route")
  }

  @ViewBuilder private func mark(_ stop: DroneRouteStop) -> some View {
    Group {
      if stop.rawValue < current.rawValue {
        Circle().fill(MuiTokens.textMuted)
          .overlay { MuiIcon(name: "check", size: .xs, color: MuiTokens.bg) }
      } else if stop == current {
        Circle().fill(MuiTokens.active)
          .background {
            Circle().fill(MuiTokens.active.opacity(TransitTokens.ink4))
              .padding(-TransitTokens.space[0])
          }
      } else {
        Circle().strokeBorder(MuiTokens.borderHi, lineWidth: 2)
      }
    }
    .frame(width: Self.dot, height: Self.dot)
  }
}
