import Foundation

/// Checks strip/tile extents without decoding the 100MP image. Classic TIFF only.
enum TIFFPayloadValidator {
  struct ImageInfo {
    let width: Int
    let height: Int
  }

  @discardableResult
  static func validate(_ url: URL) throws -> ImageInfo {
    let file = try FileHandle(forReadingFrom: url)
    defer { try? file.close() }
    let size = try file.seekToEnd()
    func read(_ offset: UInt64, _ count: Int) throws -> [UInt8] {
      guard count >= 0, offset <= size, UInt64(count) <= size - offset else {
        throw ProbeFailure.message("The DNG contains a truncated TIFF structure or image payload.")
      }
      try file.seek(toOffset: offset)
      let bytes = [UInt8](try file.read(upToCount: count) ?? Data())
      guard bytes.count == count else { throw ProbeFailure.message("The DNG ended unexpectedly.") }
      return bytes
    }
    let header = try read(0, 8)
    guard header[0...1].elementsEqual([0x49, 0x49]) || header[0...1].elementsEqual([0x4d, 0x4d])
    else {
      throw ProbeFailure.message("Not a TIFF-based DNG.")
    }
    let little = header[0] == 0x49
    func word(_ bytes: [UInt8], _ offset: Int) -> UInt16 {
      little ? bytes.u16(offset) : UInt16(bytes[offset]) << 8 | UInt16(bytes[offset + 1])
    }
    func long(_ bytes: [UInt8], _ offset: Int) -> UInt32 {
      little
        ? bytes.u32(offset) : UInt32(word(bytes, offset)) << 16 | UInt32(word(bytes, offset + 2))
    }
    guard word(header, 2) == 42 else {
      throw ProbeFailure.message("Unsupported TIFF layout (expected classic DNG).")
    }
    var pending = [UInt64(long(header, 4))]
    var visited = Set<UInt64>()
    var imagePayloads = 0
    var dngVersion = false
    var rawImages: [ImageInfo] = []
    while let offset = pending.popLast() {
      try Task.checkCancellation()
      if offset == 0 { continue }
      guard visited.insert(offset).inserted, visited.count <= 64, offset >= 8 else {
        throw ProbeFailure.message("Invalid or excessive TIFF directory chain.")
      }
      let count = Int(word(try read(offset, 2), 0))
      guard count <= 4096 else {
        throw ProbeFailure.message("TIFF directory exceeds probe limits.")
      }
      let entries = try read(offset + 2, count * 12 + 4)
      var offsets: [UInt32] = []
      var counts: [UInt32] = []
      var width: UInt32 = 0
      var height: UInt32 = 0
      var photometric: UInt32 = 0
      for index in 0..<count {
        let entry = Array(entries[(index * 12)..<(index * 12 + 12)])
        let tag = word(entry, 0)
        if tag == 50706 {
          guard word(entry, 2) == 1, long(entry, 4) == 4, entry[8] == 1 else {
            throw ProbeFailure.message("Invalid or unsupported DNGVersion tag.")
          }
          dngVersion = true
        }
        guard [256, 257, 262, 273, 279, 324, 325, 330].contains(tag) else { continue }
        let type = word(entry, 2)
        let amount = Int(long(entry, 4))
        guard [3, 4, 13].contains(type), (1...1_000_000).contains(amount) else {
          throw ProbeFailure.message("Unsupported TIFF image-offset field.")
        }
        let valueWidth = type == 3 ? 2 : 4
        let bytes =
          amount * valueWidth <= 4
          ? Array(entry[8..<12]) : try read(UInt64(long(entry, 8)), amount * valueWidth)
        let values = (0..<amount).map {
          valueWidth == 2 ? UInt32(word(bytes, $0 * valueWidth)) : long(bytes, $0 * valueWidth)
        }
        switch tag {
        case 256: width = values[0]
        case 257: height = values[0]
        case 262: photometric = values[0]
        case 273, 324: offsets = values
        case 279, 325: counts = values
        case 330: pending += values.map(UInt64.init)
        default: break
        }
      }
      guard offsets.count == counts.count else {
        throw ProbeFailure.message("Incomplete TIFF image-offset table.")
      }
      for (offset, count) in zip(offsets, counts) {
        guard count > 0, UInt64(offset) <= size, UInt64(count) <= size - UInt64(offset) else {
          throw ProbeFailure.message("A DNG strip or tile extends beyond the downloaded file.")
        }
        imagePayloads += 1
      }
      if [32803, 34892].contains(photometric), width > 0, height > 0, !offsets.isEmpty {
        rawImages.append(ImageInfo(width: Int(width), height: Int(height)))
      }
      pending.append(UInt64(long(entries, count * 12)))
    }
    guard imagePayloads > 0 else {
      throw ProbeFailure.message("No complete image payload was found in the DNG.")
    }
    guard dngVersion,
      let raw = rawImages.max(by: {
        UInt64($0.width) * UInt64($0.height) < UInt64($1.width) * UInt64($1.height)
      })
    else {
      throw ProbeFailure.message(
        "The response has no DNGVersion tag or complete CFA/linear RAW image.")
    }
    return raw
  }
}
