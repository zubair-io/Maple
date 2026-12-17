import Foundation

// Mavic 4 Pro CompositePack layout (#5877), corroborated against 16 complete
// pages in the owner's working Fly trace. Header total is nominal allocation
// (8 + count * 518), not the variable-length serialized body size.
enum DJICompositeManifest {
  static func photos(bytes: [UInt8], count: Int) throws -> [DJIPhoto] {
    try catalogue(bytes: bytes, count: count).photos
  }

  static func catalogue(bytes: [UInt8], count: Int, panoramaParent: UInt32? = nil) throws
    -> DJICatalogue
  {
    guard (1...4096).contains(count), !bytes.isEmpty, bytes.count <= count * 518 else {
      throw invalid()
    }
    let anchors = (0..<max(0, bytes.count - 1)).filter {
      bytes[$0] == 0x19 && bytes[$0 + 1] == 6
    }
    guard anchors.count == count, anchors.first == 18 else { throw invalid() }
    let starts = anchors.map { $0 - 18 } + [bytes.count]
    var handles: Set<UInt32> = []
    var paths: Set<String> = []
    var photos: [DJIPhoto] = []
    var panoramas: [DJIPanorama] = []
    for index in 0..<count {
      let start = starts[index]
      let end = starts[index + 1]
      guard start >= 0, end - start >= 25 else { throw invalid() }
      let record = Array(bytes[start..<end])
      let (path, name) = try names(record)
      // Child record indices are subindices. The SDK restores their parent file index/storage.
      let handle = panoramaParent ?? record.u32(8)
      guard handle != 0, handle >> 30 <= 2 else { throw invalid() }
      let newHandle = handles.insert(handle).inserted
      guard newHandle || panoramaParent != nil else { throw invalid() }
      let ext = URL(fileURLWithPath: name).pathExtension
      let original = path + "." + ext
      guard paths.insert("\(handle >> 30):\(original)").inserted else { throw invalid() }
      if panoramaParent == nil, record[16] == 4, ext.uppercased() == "JPG" {
        panoramas.append(
          DJIPanorama(
            id: handle, path: original, listedBytes: record.u32(4),
            sourceCount: panoramaCount(record)))
      }
      let format: DJIPhotoFormat? =
        ext.uppercased() == "DNG"
        ? .dng
        : (panoramaParent != nil && [0, 4].contains(record[16]) && ext.uppercased() == "JPG"
          ? .jpeg : nil)
      guard let format else { continue }
      guard format != .dng || record[16] == 1, record.u32(4) > 0 else { throw invalid() }
      _ = try DJIMedia.originalURL(path: original, storage: Int(handle >> 30), format: format)
      photos.append(
        DJIPhoto(id: handle, listedBytes: record.u32(4), originalPath: original, format: format))
    }
    return DJICatalogue(
      photos: photos, panoramas: panoramas, cursor: handles.min(), recordCount: count,
      handles: handles)
  }

  private static func panoramaCount(_ record: [UInt8]) -> Int? {
    // #5877: bounded native extension prefix observed in all 60 type-4 records
    // across six complete pages. Unknown layouts do not invent a source count.
    var offset = 25
    let variableFields: [UInt8] = [0x1a, 0x1b]
    for tag in variableFields {
      guard offset + 5 <= record.count, record[offset] == tag else { return nil }
      let length = Int(record.u32(offset + 1))
      guard length >= 4, length < record.count - offset else { return nil }
      offset += 1 + length
    }
    let fixedFields: [(UInt8, Int)] = [(0x1d, 29), (3, 2), (2, 4)]
    for (tag, length) in fixedFields {
      guard offset + length <= record.count, record[offset] == tag else { return nil }
      offset += length
    }
    guard offset + 4 <= record.count, record[offset] == 5 else { return nil }
    return Int(record.u16(offset + 2) & 0x3fff)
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

  private static func invalid() -> ProbeFailure {
    .message(
      "Incomplete, ambiguous or unsupported Mavic 4 Pro media records. No partial list was accepted."
    )
  }
}
