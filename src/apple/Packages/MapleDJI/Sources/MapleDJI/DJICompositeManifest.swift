import Foundation

// Mavic 4 Pro CompositePack layout (#5877), corroborated against 16 complete
// pages in the owner's working Fly trace. Header total is nominal allocation
// (8 + count * 518), not the variable-length serialized body size.
enum DJICompositeManifest {
  static func photos(bytes: [UInt8], count: Int) throws -> [DJIPhoto] {
    try catalogue(bytes: bytes, count: count).photos
  }

  static func catalogue(bytes: [UInt8], count: Int) throws -> DJICatalogue {
    guard (1...4096).contains(count), !bytes.isEmpty, bytes.count <= count * 518 else {
      throw invalid()
    }
    let candidates = (0..<max(0, bytes.count - 1)).filter {
      bytes[$0] == 0x19 && bytes[$0 + 1] == 6
    }
    // A size or a handle can hold the same two bytes, but no path follows it.
    let anchors =
      candidates.count == count ? candidates : candidates.filter { pathFollows($0, in: bytes) }
    guard anchors.count == count, anchors.first == 18 else { throw invalid() }
    let starts = anchors.map { $0 - 18 } + [bytes.count]
    var handles: Set<UInt32> = []
    var paths: Set<String> = []
    var photos: [DJIPhoto] = []
    for index in 0..<count {
      let start = starts[index]
      let end = starts[index + 1]
      guard start >= 0, end - start >= 25 else { throw invalid() }
      let record = Array(bytes[start..<end])
      let (path, name) = try names(record)
      let handle = record.u32(8)
      guard handle != 0, handle >> 30 <= 2, handles.insert(handle).inserted else {
        throw invalid()
      }
      let ext = URL(fileURLWithPath: name).pathExtension
      let original = path + "." + ext
      guard paths.insert("\(handle >> 30):\(original)").inserted else { throw invalid() }
      // Type 4 is a panorama's stitched JPEG, which its originals stand for.
      let format: DJIPhotoFormat
      switch (record[16], ext.uppercased()) {
      case (_, "DNG"): format = .dng
      case (0, "JPG") where record.u32(4) > 0: format = .jpeg
      default: continue
      }
      guard format != .dng || record[16] == 1, record.u32(4) > 0 else { throw invalid() }
      _ = try DJIMedia.originalURL(path: original, storage: Int(handle >> 30), format: format)
      photos.append(
        DJIPhoto(id: handle, listedBytes: record.u32(4), originalPath: original, format: format))
    }
    return DJICatalogue(
      photos: photos, cursor: handles.min(), recordCount: count, handles: handles)
  }

  private static func pathFollows(_ anchor: Int, in bytes: [UInt8]) -> Bool {
    let path = anchor + 7
    return path + 11 <= bytes.count && bytes[path] == 0x1a
      && Array(bytes[(path + 2)..<(path + 6)]) == [0, 0, 0, 1]
      && Array(bytes[(path + 6)..<(path + 11)]) == Array("DCIM/".utf8)
  }

  private static func names(_ record: [UInt8]) throws -> (String, String) {
    var paths: [String] = []
    var filenames: [String] = []
    for i in 0..<(record.count - 1) {
      let length = Int(record[i + 1])
      if record[i] == 0x1a, i + 6 <= record.count,
        Array(record[(i + 2)..<(i + 6)]) == [0, 0, 0, 1]
      {
        guard length > 6, i + length <= record.count,
          let value = String(bytes: record[(i + 6)..<(i + length)], encoding: .ascii),
          value.hasPrefix("DCIM/"), safe(value, path: true)
        else { throw invalid() }
        paths.append(value)
      }
      if record[i] == 0x0d, i + 2 + length <= record.count,
        let value = String(bytes: record[(i + 2)..<(i + 2 + length)], encoding: .ascii),
        safe(value, path: false), (2...5).contains(URL(fileURLWithPath: value).pathExtension.count)
      {
        filenames.append(value)
      }
    }
    guard paths.count == 1, filenames.count == 1,
      paths[0].split(separator: "/").count >= 3,
      URL(fileURLWithPath: paths[0]).lastPathComponent
        == URL(fileURLWithPath: filenames[0]).deletingPathExtension().lastPathComponent
    else { throw invalid() }
    return (paths[0], filenames[0])
  }

  private static func safe(_ value: String, path: Bool) -> Bool {
    guard !value.isEmpty,
      value.utf8.allSatisfy({ byte in
        (48...57).contains(byte) || (65...90).contains(byte) || (97...122).contains(byte)
          || [0x5f, 0x2e, 0x2d].contains(byte) || (path && byte == 0x2f)
      })
    else { return false }
    return value.split(separator: "/", omittingEmptySubsequences: false).allSatisfy {
      !$0.isEmpty && $0 != "." && $0 != ".."
    }
  }

  private static func invalid() -> DJIFailure {
    .message(
      "Incomplete, ambiguous or unsupported Mavic 4 Pro media records. No partial list was accepted."
    )
  }
}
