import Foundation

/// Proves an MP4 or MOV whole by its own table of contents.
enum DJIVideoFile {
  /// The file starts with its kind, and holds both its index and its pictures
  /// up to their last byte. What DJI writes after those two is left alone.
  static func validate(_ url: URL) throws {
    let handle = try FileHandle(forReadingFrom: url)
    defer { try? handle.close() }
    let size = try handle.seekToEnd()
    var offset: UInt64 = 0
    var missing: Set<String> = ["ftyp", "moov", "mdat"]
    while !missing.isEmpty {
      guard let box = try box(at: offset, in: handle, size: size),
        offset > 0 || box.kind == "ftyp"
      else { throw DJIFailure.message("The response is not a complete video original.") }
      missing.remove(box.kind)
      offset = box.end
    }
  }

  private static func box(at offset: UInt64, in handle: FileHandle, size: UInt64) throws
    -> (kind: String, end: UInt64)?
  {
    guard offset + 8 <= size else { return nil }
    try handle.seek(toOffset: offset)
    guard let head = try handle.read(upToCount: 16), head.count >= 8 else { return nil }
    let number = { (range: Range<Int>) in
      head.dropFirst(range.lowerBound).prefix(range.count).reduce(UInt64(0)) {
        $0 << 8 | UInt64($1)
      }
    }
    let kind = String(decoding: head.dropFirst(4).prefix(4), as: UTF8.self)
    let short = number(0..<4)
    // 1 says that the length follows in full, 0 that the box is the last.
    guard short != 1 || head.count == 16 else { return nil }
    let length = short == 1 ? number(8..<16) : short == 0 ? size - offset : short
    guard length >= (short == 1 ? 16 : 8), length <= size - offset else { return nil }
    return (kind, offset + length)
  }
}
