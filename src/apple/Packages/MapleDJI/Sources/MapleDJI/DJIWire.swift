import Foundation
import OSLog

/// Never given identities, network names or passwords.
let djiLog = Logger(subsystem: "app.justmaple.aperture", category: "drone")

// Framing adapted from KonradIT/osmosis, pinned in THIRD_PARTY_NOTICES.txt.
enum DJIFailure: LocalizedError, Equatable {
  /// The drone asked for the encrypted credential exchange (12/92).
  case encryptedPairing
  case notApproved
  case timedOut
  case wifiDeclined
  case connectionLost
  /// This device could not write the copy.
  case notStored
  /// Nothing answered where the drone lists its photos.
  case noAnswer
  case noStorage
  case message(String)

  var errorDescription: String? {
    switch self {
    case .encryptedPairing:
      "This drone\u{2019}s software asks for a kind of pairing Maple does not know yet."
    case .notApproved: "The drone did not accept this device."
    case .timedOut: "The drone did not answer over Bluetooth. Hold it close and try again."
    case .wifiDeclined: "Maple needs the drone\u{2019}s Wi-Fi to read its photos."
    case .connectionLost: "The drone\u{2019}s Wi-Fi dropped."
    case .notStored: "This device could not store the copy. Check how much room is left."
    case .noAnswer: "The drone did not answer over Wi-Fi. Close DJI Fly and try again."
    case .noStorage:
      "Nothing to read here. The drone has no card in this slot, or it has no photos."
    case .message(let text): text
    }
  }
}

extension Array where Element == UInt8 {
  func u16(_ offset: Int) -> UInt16 {
    UInt16(self[offset]) | UInt16(self[offset + 1]) << 8
  }
  func u32(_ offset: Int) -> UInt32 {
    UInt32(u16(offset)) | UInt32(u16(offset + 2)) << 16
  }
  static func le16(_ value: UInt16) -> [UInt8] {
    [UInt8(truncatingIfNeeded: value), UInt8(truncatingIfNeeded: value >> 8)]
  }
  static func le32(_ value: UInt32) -> [UInt8] {
    le16(UInt16(truncatingIfNeeded: value)) + le16(UInt16(truncatingIfNeeded: value >> 16))
  }
  static func hex(_ text: String) -> [UInt8] {
    let chars = [Character](text.filter { !$0.isWhitespace })
    return stride(from: 0, to: chars.count - 1, by: 2).compactMap {
      UInt8(String(chars[$0...($0 + 1)]), radix: 16)
    }
  }
}

struct DJIFrame: Equatable {
  let sender: UInt8
  let receiver: UInt8
  let sequence: UInt16
  let flags: UInt8
  let set: UInt8
  let command: UInt8
  let payload: [UInt8]

  init(
    sender: UInt8 = 2, receiver: UInt8 = 7, sequence: UInt16 = 0x8000,
    flags: UInt8 = 0x40, set: UInt8 = 7, command: UInt8, payload: [UInt8] = []
  ) {
    self.sender = sender
    self.receiver = receiver
    self.sequence = sequence
    self.flags = flags
    self.set = set
    self.command = command
    self.payload = payload
  }

  static func crc8(_ bytes: some Sequence<UInt8>) -> UInt8 {
    bytes.reduce(UInt8(0x77)) { crc, byte in
      (0..<8).reduce(crc ^ byte) { value, _ in
        value & 1 == 1 ? (value >> 1) ^ 0x8c : value >> 1
      }
    }
  }

  static func crc16(_ bytes: some Sequence<UInt8>) -> UInt16 {
    bytes.reduce(UInt16(0x3692)) { crc, byte in
      (0..<8).reduce(crc ^ UInt16(byte)) { value, _ in
        value & 1 == 1 ? (value >> 1) ^ 0x8408 : value >> 1
      }
    }
  }

  var bytes: [UInt8] {
    precondition(payload.count <= 1010)
    let length = UInt16(payload.count + 13) | 0x0400
    let header: [UInt8] = [0x55] + .le16(length)
    let body =
      header + [Self.crc8(header), sender, receiver] + .le16(sequence)
      + [flags, set, command] + payload
    return body + .le16(Self.crc16(body))
  }

  static func scan(_ bytes: [UInt8]) -> [DJIFrame] {
    guard bytes.count >= 13 else { return [] }
    return (0...(bytes.count - 13)).compactMap { offset in
      guard bytes[offset] == 0x55, bytes[offset + 2] >> 2 == 1 else { return nil }
      let length = Int(bytes.u16(offset + 1) & 0x3ff)
      guard length >= 13, offset + length <= bytes.count,
        crc8(bytes[offset..<(offset + 3)]) == bytes[offset + 3],
        crc16(bytes[offset..<(offset + length - 2)]) == bytes.u16(offset + length - 2)
      else { return nil }
      return DJIFrame(
        sender: bytes[offset + 4], receiver: bytes[offset + 5],
        sequence: bytes.u16(offset + 6), flags: bytes[offset + 8],
        set: bytes[offset + 9], command: bytes[offset + 10],
        payload: Array(bytes[(offset + 11)..<(offset + length - 2)]))
    }
  }

  static func pack(_ value: String) throws -> [UInt8] {
    let bytes = Array(value.utf8)
    guard bytes.count <= 255 else { throw DJIFailure.message("DJI string is too long.") }
    return [UInt8(bytes.count)] + bytes
  }

  // Only the documented, bounded pairing status fields are safe to include in diagnostics.
  var pairingStatusSummary: String? {
    guard set == 7, command == 0x45 || command == 0x46 else { return nil }
    let expectedCount = command == 0x45 ? 2 : 1
    let status =
      payload.count == expectedCount
      ? payload.map { String(format: "%02x", $0) }.joined(separator: " ")
      : "unexpected length \(payload.count)"
    return String(format: "BLE pairing %02x/%02x flags=%02x status=", set, command, flags) + status
  }

  func validatePairingApproval() throws {
    guard set == 7, command == 0x46, flags & 0x80 == 0, payload == [1] else {
      throw DJIFailure.notApproved
    }
  }

  func pairingAcknowledgement() throws -> DJIFrame {
    guard set == 7, command == 0x46, flags & 0x80 == 0, (1...2).contains(payload.count) else {
      throw DJIFailure.message("Unsupported Bluetooth permission notification.")
    }
    return DJIFrame(receiver: sender, sequence: sequence, flags: 0xc0, command: 0x46, payload: [0])
  }

  static func credential(_ payload: [UInt8]) throws -> String {
    guard payload.count >= 2, payload[0] == 0, Int(payload[1]) == payload.count - 2,
      let text = String(bytes: payload.dropFirst(2), encoding: .utf8),
      !text.isEmpty,
      text.unicodeScalars.allSatisfy({ !CharacterSet.controlCharacters.contains($0) })
    else {
      throw DJIFailure.encryptedPairing
    }
    return text
  }
}

struct DJIStream {
  private var buffer: [UInt8] = []

  mutating func append(_ incoming: [UInt8]) -> [DJIFrame] {
    buffer += incoming
    var frames: [DJIFrame] = []
    while buffer.count >= 13 {
      guard buffer[0] == 0x55, buffer[2] >> 2 == 1,
        DJIFrame.crc8(buffer.prefix(3)) == buffer[3]
      else {
        buffer.removeFirst()
        continue
      }
      let length = Int(buffer.u16(1) & 0x3ff)
      guard length >= 13 else {
        buffer.removeFirst()
        continue
      }
      guard buffer.count >= length else { break }
      let candidates = DJIFrame.scan(Array(buffer.prefix(length)))
      if candidates.isEmpty {
        buffer.removeFirst()
      } else {
        frames += candidates
        buffer.removeFirst(length)
      }
    }
    return frames
  }
}
