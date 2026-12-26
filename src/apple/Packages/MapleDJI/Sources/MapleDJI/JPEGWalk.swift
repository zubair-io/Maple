import Foundation

/// Follows a JPEG's markers to its real end, so an EXIF thumbnail's end marker
/// cannot pass for the main image's.
enum JPEGWalk {
  struct Image: Equatable {
    /// One past the end marker.
    let end: Int
    /// False for the lossless JPEG tiles a DNG keeps its raw data in.
    let isPicture: Bool
  }

  /// Nil when no complete JPEG starts at `start`.
  static func image(in data: UnsafeRawBufferPointer, at start: Int) -> Image? {
    guard start + 4 <= data.count, data[start] == 0xff, data[start + 1] == 0xd8 else { return nil }
    var offset = start + 2
    var entropy = false
    var hasScan = false
    var isPicture = false
    while offset < data.count {
      if data[offset] != 0xff {
        guard entropy else { return nil }
        offset += 1
        continue
      }
      offset += 1
      while offset < data.count && data[offset] == 0xff { offset += 1 }
      guard offset < data.count else { return nil }
      let marker = data[offset]
      offset += 1
      if marker == 0 || (0xd0...0xd7).contains(marker) {
        guard entropy else { return nil }
        continue
      }
      if marker == 0xd9 { return hasScan ? Image(end: offset, isPicture: isPicture) : nil }
      if marker == 0x01 { continue }
      guard marker != 0xd8, offset + 2 <= data.count else { return nil }
      let length = Int(data[offset]) << 8 | Int(data[offset + 1])
      guard length >= 2, length <= data.count - offset else { return nil }
      offset += length
      entropy = marker == 0xda
      hasScan = hasScan || entropy
      isPicture = isPicture || (0xc0...0xc2).contains(marker)
    }
    return nil
  }

  /// The largest complete picture held in the start of an original.
  static func largestPicture(in data: Data) -> Data? {
    let range = data.withUnsafeBytes { bytes -> Range<Int>? in
      var best: Range<Int>?
      var offset = 0
      while offset + 4 <= bytes.count {
        guard bytes[offset] == 0xff, bytes[offset + 1] == 0xd8, bytes[offset + 2] == 0xff,
          let image = image(in: bytes, at: offset), image.isPicture
        else {
          offset += 1
          continue
        }
        if image.end - offset > best?.count ?? 0 { best = offset..<image.end }
        offset = image.end
      }
      return best
    }
    return range.map {
      data.subdata(in: (data.startIndex + $0.lowerBound)..<(data.startIndex + $0.upperBound))
    }
  }
}
