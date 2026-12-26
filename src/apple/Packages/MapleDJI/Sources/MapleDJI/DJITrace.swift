import Foundation

/// What passed between Maple and the drone while the list was read, for
/// telling why it could not be. It holds no identity, name or place.
struct DJITrace {
  /// How the first session opened, and what happened last.
  private static let firstLines = 30
  private static let mostLines = 80
  private let start = ContinuousClock.now
  private var lines: [String] = []
  private var packets: [UInt8: Int] = [:]
  private var steps: [UInt16: Int] = [:]
  private var lastStep: UInt16?
  private var messages: [String: Int] = [:]
  private var pageStart: [UInt8] = []
  private var stream: [String: Int] = [:]

  mutating func note(_ text: String) {
    let elapsed = (ContinuousClock.now - start) / .seconds(1)
    lines.append(String(format: "+%.1f s ", elapsed) + text)
    if lines.count > Self.mostLines { lines.remove(at: Self.firstLines) }
  }

  mutating func beginSession() { lastStep = nil }

  mutating func beginPage() {
    messages = [:]
    steps = [:]
    pageStart = []
  }

  /// `steps` tells whether a packet was lost or sent twice on the way.
  mutating func receive(packet: [UInt8]) {
    packets[packet[6], default: 0] += 1
    guard packet[6] == 3 else { return }
    let number = packet.u16(4)
    if let lastStep { steps[number &- lastStep, default: 0] += 1 }
    lastStep = number
  }

  /// Tells what the drone sends when it does not answer: the kinds only, as
  /// "00/99>02" for a message of that kind to receiver 02.
  mutating func receive(frame: DJIFrame) {
    stream[
      String(format: "%02x/%02x>%02x", frame.set, frame.command, frame.receiver), default: 0] += 1
  }

  mutating func receive(message: DJIFrame) {
    let kind = message.payload.count > 1 ? String(format: "%02x", message.payload[1]) : "-"
    messages[
      String(format: "%02x/%02x:", message.command, message.flags) + kind, default: 0] += 1
    if pageStart.isEmpty, message.command == 0x27, kind == "01" {
      pageStart = Array(message.payload.prefix(400))
    }
  }

  var facts: [String] {
    [
      "Packets: \(Self.census(packets.map { (String(format: "%02x", $0.key), $0.value) }))",
      "Kinds sent: \(Self.census(stream.map { ($0.key, $0.value) }, most: 60))",
      "Packet steps: \(Self.census(steps.map { (String($0.key), $0.value) }))",
      "List messages: \(Self.census(messages.map { ($0.key, $0.value) }))",
      "Page start: \(DJIListReport.masked(pageStart: pageStart))",
    ] + lines
  }

  static func census(_ counts: [(String, Int)], most: Int = 12) -> String {
    counts.isEmpty
      ? "none"
      : counts.sorted { $0.1 == $1.1 ? $0.0 < $1.0 : $0.1 > $1.1 }.prefix(most)
        .map { "\($0.0)=\($0.1)" }.joined(separator: " ")
  }
}
