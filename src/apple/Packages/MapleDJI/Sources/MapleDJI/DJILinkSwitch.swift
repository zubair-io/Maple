import Foundation

/// Which way a drone sends what it is asked for, from its own beacon. A drone
/// that was just switched on keeps its files on the radio to its controller:
/// it hears a phone's requests over Wi-Fi and has no way to answer them.
struct DJILinkModes: Equatable, Sendable {
  static let wifiOnly: UInt8 = 4
  /// How commands, live view and files travel.
  let links: [UInt8]
  /// Whether live view and files are on Wi-Fi, by the drone's own count.
  let services: [UInt8]

  init?(beacon: DJIFrame) {
    guard DJIWLM.peerDeviceID(from: beacon) != nil else { return nil }
    links = Array(beacon.payload[24..<27])
    services = Array(beacon.payload[52..<54])
  }

  var filesUseWiFi: Bool { links[2] == Self.wifiOnly && services[1] == 1 }

  var summary: String {
    "links \(links.map(String.init).joined(separator: "-")), services \(services.map(String.init).joined(separator: "-"))"
  }
}

/// Asks a drone to send its files over Wi-Fi, as DJI Fly does before its album
/// opens (#5877). The drone answers with what it agreed to, and then both sides
/// tell each other how the change went. Layouts from DJI Fly 1.21.18
/// libsdk_jni.so: wlm_change_link_mode_switch_req, wlm_link_sw_nego_res_proc
/// and __wlm_link_sw_result_internal_sync; 1.21.22 has the same.
struct DJILinkSwitch {
  enum Stage: Equatable {
    case asked
    case agreed(links: [UInt8])
    case done
    case failed(code: UInt8)
  }

  private static let ask: UInt8 = 0x02
  private static let result: UInt8 = 0x06
  private static let agreement: UInt8 = 0x08

  let localID: [UInt8]
  let peerID: [UInt8]
  private(set) var stage = Stage.asked

  /// What to send now, and again if the drone stays silent.
  func message(modes: DJILinkModes, sequence: UInt16) -> DJIFrame? {
    switch stage {
    case .asked:
      // Commands over both, live view left as it is, files over Wi-Fi; asked by
      // the app (0x0200) for its downloads (1), to be on Wi-Fi (1).
      frame(
        Self.ask, sequence: sequence,
        payload: [5, 0xff, DJILinkModes.wifiOnly, 0, 0] + .le16(0x0200) + [1, 1] + modes.services)
    case .agreed:
      frame(Self.result, sequence: sequence, payload: localID + peerID + [0] + .le32(0))
    case .done, .failed: nil
    }
  }

  /// Takes in what the drone says about the change, and returns the answer.
  mutating func accept(_ request: DJIFrame) -> DJIFrame? {
    guard request.set == 0x51, request.flags & 0x80 == 0, request.payload.count >= 47,
      Array(request.payload[..<23]) == peerID, Array(request.payload[23..<46]) == localID
    else { return nil }
    switch request.command {
    case Self.agreement where request.payload.count >= 49:
      if stage == .asked { stage = .agreed(links: Array(request.payload[46..<49])) }
      return answer(request, status: 0)
    case Self.result:
      let code = request.payload[46]
      stage = code == 0 ? .done : .failed(code: code)
      return answer(request, status: code)
    default: return nil
    }
  }

  private func answer(_ request: DJIFrame, status: UInt8) -> DJIFrame {
    DJIFrame(
      sender: request.receiver, receiver: request.sender, sequence: request.sequence,
      flags: request.flags | 0x80, set: 0x51, command: request.command, payload: peerID + [status])
  }

  private func frame(_ command: UInt8, sequence: UInt16, payload: [UInt8]) -> DJIFrame {
    DJIFrame(
      sender: 0xee, receiver: 0xe9, sequence: sequence, flags: 0x40, set: 0x51, command: command,
      payload: payload)
  }
}
