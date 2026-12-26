import Foundation

// Experimental WLM beacon (#5877). Mutable field offsets corroborated against
// DJI Fly 1.21.18 libsdk_jni.so, wlm_xmit_beacon at 0x5352ad4.
// Initial profile 5 is loaded by wlm_parse_config at 0x534bdc8.
// Byte 53, files over Wi-Fi, is as in the owner's DJI Fly trace. Remaining
// capability fields retain the pinned Mavic 3 reference defaults.
enum DJIWLM {
  // APK WlmAssistantLogic::SendDeviceSnAndWifiLinkInfo (0x260a768),
  // corroborated by the owner's DJI Fly trace: raw 07/93 precedes 51/17.
  static func identityReport(identity: String, remotePort: UInt16) throws -> [UInt8] {
    guard remotePort != 0 else { throw DJIFailure.message("Invalid drone UDP port.") }
    return [1] + [UInt8].le16(remotePort) + [0]
      + Array(try deviceID(identity: identity).dropFirst(3))
  }

  static func localIDHash(identity: String) throws -> UInt32 {
    try serialHash(Array(deviceID(identity: identity).dropFirst(3)))
  }

  private static func serialHash(_ bytes: [UInt8]) throws -> UInt32 {
    let serial = Array(bytes.prefix(while: { $0 != 0 }).prefix(20))
    guard !serial.isEmpty, serial.allSatisfy({ (0x20...0x7e).contains($0) }) else {
      throw DJIFailure.message("Unsupported WLM serial encoding.")
    }
    return UInt32(
      (serial + Array("_0".utf8)).reduce(UInt64(0)) {
        (($0 << 8) | UInt64($1)) % 4_294_967_291
      })
  }

  // Captured WLM attribute v2, one fragment, Wi-Fi. The sequence is u32
  // here and its low u16 is also the outer DUML sequence. No captured IDs.
  static func envelope(_ inner: DJIFrame, identity: String, sequence: UInt32) throws -> DJIFrame {
    guard inner.payload.count + 13 <= 985 else {
      throw DJIFailure.message("A message to the drone is too long.")
    }
    let tail =
      [UInt8].le32(try localIDHash(identity: identity)) + [2] + .le32(sequence)
      + [0xff, 0xff, 0xff, 0xff, 1, 0x82] + [UInt8](repeating: 0, count: 7)
    return DJIFrame(
      sender: 0x3b, receiver: 0xe9, sequence: UInt16(truncatingIfNeeded: sequence), flags: 0,
      set: 0x51, command: 1, payload: inner.bytes + tail)
  }

  static func deviceID(identity: String) throws -> [UInt8] {
    let identifier = Array(identity.utf8)
    guard identifier.count == 19, identifier.allSatisfy({ (0x20...0x7e).contains($0) }) else {
      throw DJIFailure.message("Invalid local WLM beacon identity.")
    }
    return [4, 2, 0] + identifier + [0]
  }

  static func identityBeacon(
    identity: String, counter: UInt32, uptimeMilliseconds: UInt32, session: UInt16
  ) throws -> [UInt8] {
    guard session != 0 else { throw DJIFailure.message("Invalid local WLM beacon session.") }
    var payload = [UInt8](repeating: 0, count: 55)
    payload[0] = 5
    payload.replaceSubrange(1..<24, with: try deviceID(identity: identity))
    payload.replaceSubrange(24..<39, with: [UInt8].hex("050104000000000000010000010101"))
    payload.replaceSubrange(39..<43, with: [UInt8].le32(counter))
    payload.replaceSubrange(43..<47, with: [UInt8].le32(uptimeMilliseconds))
    payload.replaceSubrange(49..<51, with: [UInt8].le16(session))
    payload[53] = 1
    return payload
  }

  static func peerDeviceID(from beacon: DJIFrame) -> [UInt8]? {
    guard beacon.set == 0x51, beacon.command == 0x13, beacon.payload.count == 55,
      beacon.payload.u16(49) != 0
    else { return nil }
    return Array(beacon.payload[1..<24])
  }

  // Native dispatch 0x535bea0 -> request handler 0x5351414. Echo unknown
  // fields only for an incoming request addressed to us by the beaconed peer.
  static func registrationReply(
    to request: DJIFrame, localID: [UInt8], peerID: [UInt8]
  ) -> DJIFrame? {
    guard request.set == 0x51, request.command == 0x17, request.flags & 0x80 == 0,
      request.payload.count == 61, localID.count == 23, peerID.count == 23,
      Array(request.payload[1..<24]) == peerID,
      Array(request.payload[24..<47]) == localID
    else { return nil }
    var payload = request.payload
    payload[53] = 0
    return DJIFrame(
      sender: request.receiver, receiver: request.sender, sequence: request.sequence,
      flags: request.flags | 0x80, set: 0x51, command: 0x17, payload: payload)
  }

  // ACK only the observed peer capability push, without advertising Fly's
  // unsupported feature flags. Native handlers 0x5373268/0x5371adc.
  static func capabilityReply(to request: DJIFrame, localID: [UInt8], peerID: [UInt8]) -> DJIFrame?
  {
    guard request.set == 0x51, request.command == 0x41, request.flags & 0x80 == 0,
      request.payload.count == 58, localID.count == 23, peerID.count == 23,
      request.payload[0] == 0, request.payload[1] == 2, request.payload[2] == 0,
      request.payload.u16(7) == 49,
      let localHash = try? serialHash(Array(localID.dropFirst(3))),
      let peerHash = try? serialHash(Array(peerID.dropFirst(3))),
      request.payload.u32(3) == peerHash
    else { return nil }
    var offset = 9
    for (tag, size): (UInt8, Int) in [(11, 9), (6, 17), (10, 17)] {
      guard request.payload[offset] == tag, request.payload[offset + 1] == size else { return nil }
      offset += size + 2
    }
    guard offset == request.payload.count else { return nil }
    let payload = [UInt8]([0, 0, 0, 2, 0]) + .le32(localHash) + [6, 0, 11, 0, 6, 0, 10, 0]
    return DJIFrame(
      sender: request.receiver, receiver: request.sender, sequence: request.sequence,
      flags: request.flags | 0x80, set: 0x51, command: 0x41, payload: payload)
  }
}
