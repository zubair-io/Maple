import MapleDJI
import MapleLibraryUI
import MapleTheme
import MapleUI
import SwiftUI

#if os(iOS)
  import UIKit
#endif

/// What the reader has to do, or wait for, before the drone can be read.
struct DroneConnecting: View {
  let model: DroneImportModel

  private var session: DJIDroneSession { model.session }

  var body: some View {
    VStack(alignment: .leading, spacing: TransitTokens.space[4]) {
      switch session.phase {
      case .finding: finding
      case .pairing where session.isImporting, .joining where session.isImporting: returning
      case .pairing:
        DroneMessage(
          title: "Connecting to the drone.",
          detail: "Keep it switched on and close. This takes a few seconds.")
        stop
      case .approving(let deadline): approving(until: deadline)
      case .notApproved: notApproved
      case .joining where !session.joinsForYou:
        DroneMessage(
          title: "Connecting to the drone again.",
          detail: "Keep it switched on and close, and stay on its Wi-Fi.")
        stop
      case .joining: joining
      case .joinYourself: joinYourself
      case .browsing, .lost, .copying, .stopped, .done: EmptyView()
      }
    }
    .frame(maxWidth: .infinity, alignment: .leading)
  }

  private var stop: some View {
    BrowsePill("Stop", id: "drone-stop") { session.find() }
  }

  @ViewBuilder private var finding: some View {
    switch session.bluetooth {
    case .off:
      DroneMessage(
        title: "Turn Bluetooth on.",
        detail: "Maple finds the drone over Bluetooth. Turn it on in Control Center.")
      joinLink
    case .unauthorized:
      DroneMessage(
        title: "Let Maple use Bluetooth.",
        detail: "Maple finds the drone over Bluetooth. Allow it in Settings, under Maple.")
      #if os(iOS)
        DroneActions {
          BrowsePill("Open Settings", isFilled: true, id: "drone-open-settings") {
            guard let url = URL(string: UIApplication.openSettingsURLString) else { return }
            UIApplication.shared.open(url)
          }
          joinLink
        }
      #endif
    case .starting, .looking:
      DroneMessage(
        title: "Switch the drone on and keep it close.",
        detail:
          "Maple finds it over Bluetooth. Close DJI Fly first: the drone talks to one app at a time."
      )
      if let failure = session.findingFailure { DroneProblem(text: failure) }
      VStack(alignment: .leading, spacing: 0) {
        ForEach(session.devices) { device in
          DroneDeviceRow(device: device, isKnown: session.isKnown(device)) {
            session.connect(to: device)
          }
        }
        HStack(spacing: TransitTokens.space[2]) {
          DroneWaitingDot().frame(width: TransitTokens.space[5])
          Text(session.devices.isEmpty ? "Looking for a drone" : "Still looking for others")
            .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
            .foregroundStyle(MuiTokens.textMuted)
        }
        .frame(minHeight: TransitTokens.space[6])
        .accessibilityElement(children: .combine)
      }
    }
  }

  private var joinLink: some View {
    DroneLink(title: "Join the drone’s Wi-Fi yourself", id: "drone-join-yourself") {
      session.joinYourself()
    }
  }

  @ViewBuilder private func approving(until deadline: Date) -> some View {
    DroneMessage(
      title: "Hold the drone’s power button for two seconds.",
      detail:
        "It beeps and its lights change when it accepts this \(DroneImportModel.deviceName). You do this once; next time Maple connects by itself."
    )
    DroneActions {
      TimelineView(.periodic(from: .now, by: 1)) { time in
        let left = max(0, Int(deadline.timeIntervalSince(time.date).rounded(.up)))
        Text("\(left / 60):\(String(format: "%02d", left % 60)) left")
          .font(MuiTokens.transitFont(TransitTokens.Typography.value))
          .foregroundStyle(MuiTokens.changed)
          .fixedSize()
          .accessibilityLabel("\(left) seconds left")
      }
      stop
      DroneLink(title: "The drone won’t accept it", id: "drone-wont-accept") {
        session.joinYourself()
      }
      .fixedSize()
    }
  }

  @ViewBuilder private var notApproved: some View {
    DroneMessage(
      title: "The drone did not answer in time.",
      detail:
        "Try again, and hold its power button for two seconds while Maple waits. It beeps when it accepts."
    )
    DroneActions {
      BrowsePill("Try again", isFilled: true, id: "drone-try-again") { retry() }
      BrowsePill("Join its Wi-Fi yourself", id: "drone-join-yourself") { session.joinYourself() }
    }
  }

  @ViewBuilder private var joining: some View {
    DroneMessage(
      title: "Let Maple join the drone’s Wi-Fi.",
      detail:
        "Photos and videos come over the drone’s own Wi-Fi, so this \(DroneImportModel.deviceName) is off the internet until the import ends. Maple puts your Wi-Fi back afterwards."
    )
    stop
  }

  @ViewBuilder private var returning: some View {
    DroneMessage(
      title: "Connecting to the drone again.",
      detail:
        session.joinsForYou
        ? "Keep it switched on and close. If your \(DroneImportModel.deviceName) asks, let Maple join its Wi-Fi. The import then goes on where it stopped."
        : "Keep it switched on and close, and stay on its Wi-Fi. The import then goes on where it stopped."
    )
    BrowsePill("Stop", id: "drone-stop") { session.stopImport() }
  }

  @ViewBuilder private var joinYourself: some View {
    DroneMessage(
      title: "Join the drone’s Wi-Fi yourself.",
      detail:
        "This drone’s software asks for a kind of pairing Maple does not know yet. The Wi-Fi name and password are in DJI Fly, under the drone’s QuickTransfer settings."
    )
    DroneActions {
      BrowsePill("I’ve joined it", isFilled: true, id: "drone-joined") { session.useJoinedWiFi() }
      BrowsePill("Try Bluetooth again", id: "drone-try-bluetooth") { retry() }
    }
  }

  private func retry() {
    if let drone = session.drone { session.connect(to: drone) } else { session.find() }
  }
}

/// What went wrong, in ink with a sign.
struct DroneProblem: View {
  let text: String

  var body: some View {
    DroneFact(text: Text(text)) {
      MuiIcon(name: "warning", size: .sm, color: MuiTokens.textMain)
    }
    .accessibilityIdentifier("drone-problem")
  }
}

private struct DroneDeviceRow: View {
  let device: DJIDevice
  let isKnown: Bool
  let connect: () -> Void

  var body: some View {
    Button(action: connect) {
      HStack(spacing: TransitTokens.space[2]) {
        MuiIcon(name: "drone_2", size: .lg, color: MuiTokens.active)
          .frame(width: TransitTokens.space[5])
        VStack(alignment: .leading, spacing: 0) {
          Text(device.name)
            .font(MuiTokens.transitFont(TransitTokens.Typography.body))
            .foregroundStyle(MuiTokens.textMain)
          Text(isKnown ? "Nearby · used with Maple before" : "Nearby · not used with Maple before")
            .font(MuiTokens.transitFont(TransitTokens.Typography.caption))
            .foregroundStyle(MuiTokens.textMuted)
        }
        Spacer(minLength: TransitTokens.space[1])
        MuiIcon(name: "chevron_right", size: .sm, color: MuiTokens.textMain)
      }
      .multilineTextAlignment(.leading)
      .padding(.vertical, TransitTokens.space[2])
      .frame(minHeight: TransitTokens.space[7])
      .overlay(alignment: .top) { hairline }
      .overlay(alignment: .bottom) { hairline }
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel(
      "\(device.name), \(isKnown ? "used with Maple before" : "not used with Maple before")"
    )
    .accessibilityHint("Connects to this drone")
    .accessibilityIdentifier("drone-device")
  }

  private var hairline: some View { Rectangle().fill(MuiTokens.border).frame(height: 1) }
}
