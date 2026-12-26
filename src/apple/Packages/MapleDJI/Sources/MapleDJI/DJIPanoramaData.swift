import Foundation

// #5877: native SDK DUSS component reads, independently of the rejected source
// list. Neither selector establishes RAW access; only validated bytes can do that.
enum DJIPanoramaData {
  enum Kind: UInt8 {
    case original = 0
    case pano = 5
  }

  static func request(
    sequence: UInt16, parent: UInt32, subIndex: UInt8, kind: Kind = .pano
  ) -> [UInt8] {
    var body = [UInt8](repeating: 0, count: 54)
    body.replaceSubrange(0..<4, with: [UInt8].le32(parent))
    body[4] = 1
    body[6] = kind.rawValue
    body[7] = subIndex
    body.replaceSubrange(12..<16, with: [UInt8](repeating: 0xff, count: 4))
    body[38] = 1
    body[39] = 11
    body[43] = 1
    body[45] = 1
    body[46] = 9
    return [0x4a, 0x20] + .le16(0x1040) + .le16(sequence) + [0, 0, 0, 0] + body
  }

  static func close(sequence: UInt16) -> [UInt8] {
    [0x4a, 0x24, 0x0e, 0x10] + .le16(sequence) + [0, 0, 0, 0, 1, 0, 0, 0]
  }

  static func ack(sequence: UInt16, next: UInt32, pending: [UInt32]) -> [UInt8] {
    var cursor = next
    var ranges: [(UInt32, UInt32)] = []
    for index in pending.sorted() where index >= cursor {
      if index > cursor, ranges.count < 3 { ranges.append((cursor, index - cursor)) }
      cursor = index + 1
    }
    let size = UInt16(15 + ranges.count * 8)
    return [0x4a, 2] + .le16(0x1000 | size) + .le16(sequence) + [0, 0, 0, 0]
      + .le32(next) + [UInt8(ranges.count)]
      + ranges.flatMap { [UInt8].le32($0.0) + .le32($0.1) }
  }
}

actor DJIPanoramaFile {
  struct Progress: Sendable {
    let bytes: Int64
    let total: Int64
    let next: UInt32
    let pending: [UInt32]
    let complete: Bool
  }
  private let sequence: UInt16
  private let url = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  private var file: FileHandle?
  private var pending: [UInt32: [UInt8]] = [:]
  private var next: UInt32 = 0
  private var final: UInt32?
  private var expected: Int64?
  private var written: Int64 = 0

  init(sequence: UInt16) { self.sequence = sequence }

  func accept(_ payload: [UInt8]) throws -> Progress {
    guard payload.count >= 10, payload[0] == 0x4a, payload.u16(4) == sequence else {
      return progress
    }
    let kind = payload[1] & 0x1f
    if kind == 4 { throw ProbeFailure.message("The drone cancelled the panorama source transfer.") }
    guard kind == 1 else { return progress }
    guard payload.u16(2) & 0x0fff == payload.count else { throw invalid() }
    let index = payload.u32(6)
    guard index < 600_000 else { throw invalid() }
    if index < next { return progress }
    if let previous = pending[index], previous != payload { throw invalid() }
    pending[index] = payload
    guard pending.count <= 4096 else { throw invalid() }
    if payload.u16(2) & 0x1000 != 0 {
      guard final == nil || final == index else { throw invalid() }
      final = index
    }
    while let chunk = pending.removeValue(forKey: next) {
      let start: Int
      let trim: Int
      if next == 0 {
        // 32-bit full-file response header. The native total includes 13 bytes.
        guard chunk.count >= 23, chunk.u32(14) >= 13 else { throw invalid() }
        expected = Int64(chunk.u32(14)) - 13
        guard let expected, expected > 0, expected <= 512 * 1024 * 1024 else { throw invalid() }
        FileManager.default.createFile(atPath: url.path, contents: nil)
        file = try FileHandle(forWritingTo: url)
        start = 23
        trim = Int(chunk[22])
      } else {
        start = 10
        trim = 0
      }
      guard let file, let expected, chunk.count >= start + trim else { throw invalid() }
      let data = Data(chunk[start..<(chunk.count - trim)])
      guard written + Int64(data.count) <= expected else { throw invalid() }
      try file.write(contentsOf: data)
      written += Int64(data.count)
      next += 1
    }
    if let final, next == final + 1, written != expected { throw invalid() }
    return progress
  }

  var progress: Progress {
    Progress(
      bytes: written, total: expected ?? 0, next: next, pending: Array(pending.keys),
      complete: final.map { next == $0 + 1 && written == expected } ?? false)
  }

  func finish(directory: URL) async throws -> DJIOriginalReceipt {
    guard progress.complete else { throw invalid() }
    try file?.close()
    file = nil
    let reader = try FileHandle(forReadingFrom: url)
    let prefix = try reader.read(upToCount: 4) ?? Data()
    try reader.close()
    let format: DJIPhotoFormat = prefix.starts(with: [0xff, 0xd8]) ? .jpeg : .dng
    let inspected = try await DJIOriginalTransfer().inspect(url, format: format)
    try Task.checkCancellation()
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    let destination = directory.appendingPathComponent(
      "Panorama-component-response-\(UUID().uuidString).\(format.rawValue)")
    try FileManager.default.moveItem(at: url, to: destination)
    return DJIOriginalReceipt(
      url: destination, bytes: inspected.bytes, sha256: inspected.sha256,
      width: inspected.width, height: inspected.height, format: format)
  }

  func discard() {
    try? file?.close()
    file = nil
    try? FileManager.default.removeItem(at: url)
  }

  private func invalid() -> ProbeFailure {
    .message("Invalid or incomplete panorama source data. No partial source was accepted.")
  }
}
