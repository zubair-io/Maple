import Foundation

/// Which way a drone sends what it is asked for, from its own beacon.
struct DJILinkModes: Equatable, Sendable {
  static let wifiOnly: UInt8 = 4
  private let version: UInt8
  /// How commands, live view and files travel.
  let links: [UInt8]
  /// The state of live view and of files; 1 for files means Wi-Fi.
  let services: [UInt8]

  init?(beacon: DJIFrame) {
    guard DJIWLM.peerDeviceID(from: beacon) != nil else { return nil }
    version = beacon.payload[0]
    links = Array(beacon.payload[24..<27])
    services = Array(beacon.payload[52..<54])
  }

  /// Beacons before version 5 do not fill in the services.
  var filesUseWiFi: Bool {
    links[2] & Self.wifiOnly != 0 && (version < 5 || services[1] == 1)
  }

  var summary: String {
    "links \(links.map(String.init).joined(separator: "-")), services \(services.map(String.init).joined(separator: "-"))"
  }
}

/// Asks a drone to send its files over Wi-Fi (#5877). Read from DJI Fly
/// 1.21.18 libsdk_jni.so (wlm_change_link_mode_switch_req,
/// wlm_link_sw_nego_res_proc, __wlm_link_sw_result_internal_sync) and not yet
/// tried on a drone. In that code a drone whose files travel over the radio has
/// no route back to the phone, which would explain a list that never comes.
///
/// The drone says what it agreed to, then each side tells the other how the
/// change went and hears that it was told.
struct DJILinkSwitch {
  enum Step: Hashable {
    case ask, tell, hear, done
    case failed(code: UInt8)
  }

  enum Turn: Equatable {
    case send(DJIFrame)
    case wait
    case over
  }

  static let tries = 5
  private static let ask: UInt8 = 0x02
  private static let result: UInt8 = 0x06
  private static let agreement: UInt8 = 0x08

  let localID: [UInt8]
  let peerID: [UInt8]
  let modes: DJILinkModes
  /// The number of the request; the result has the next.
  let sequence: UInt16
  private var isAgreed = false
  private var isTold = false
  private var peerResult: UInt8?
  private var turns: [Step: Int] = [:]

  init(localID: [UInt8], peerID: [UInt8], modes: DJILinkModes, sequence: UInt16) {
    self.localID = localID
    self.peerID = peerID
    self.modes = modes
    self.sequence = sequence
  }

  var step: Step {
    if let peerResult, peerResult != 0 { return .failed(code: peerResult) }
    guard isAgreed || peerResult != nil else { return .ask }
    guard isTold else { return .tell }
    return peerResult == nil ? .hear : .done
  }

  /// What to do now. A step that stays unanswered is given up.
  mutating func turn() -> Turn {
    let step = step
    turns[step, default: 0] += 1
    guard turns[step, default: 0] <= Self.tries else { return .over }
    switch step {
    case .ask: return .send(request)
    case .tell: return .send(outcome)
    case .hear: return .wait
    case .done, .failed: return .over
    }
  }

  /// Takes in what the drone says about the change, and returns what to answer.
  mutating func accept(_ frame: DJIFrame) -> [DJIFrame] {
    guard frame.set == 0x51 else { return [] }
    if frame.flags & 0x80 != 0 {
      if frame.command == Self.result, frame.payload.count >= 24,
        Array(frame.payload[..<23]) == localID
      {
        isTold = true
      }
      return []
    }
    guard frame.payload.count >= 47, Array(frame.payload[..<23]) == peerID,
      Array(frame.payload[23..<46]) == localID
    else { return [] }
    switch frame.command {
    case Self.agreement where frame.payload.count >= 49:
      isAgreed = true
      return [answer(frame, status: 0)] + (isTold ? [] : [outcome])
    case Self.result:
      let code = frame.payload[46]
      peerResult = code
      return [answer(frame, status: code)]
    default: return []
    }
  }

  /// Commands over both, live view left as it is, files over Wi-Fi; asked by
  /// the app (0x0200) for its downloads (1), to be on Wi-Fi (1).
  private var request: DJIFrame {
    frame(
      Self.ask, sequence: sequence,
      payload: [5, 0xff, DJILinkModes.wifiOnly, 0, 0] + .le16(0x0200) + [1, 1] + modes.services)
  }

  private var outcome: DJIFrame {
    frame(Self.result, sequence: sequence &+ 1, payload: localID + peerID + [0] + .le32(0))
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
