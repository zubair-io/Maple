import Foundation

// Mavic 4 Pro CompositePack layout (#5877), corroborated against 16 complete
// pages in the owner's working Fly trace. Header total is nominal allocation
// (8 + count * 518), not the variable-length serialized body size.
enum DJICompositeManifest {
  static func photos(bytes: [UInt8], count: Int) throws -> [DJIPhoto] {
    try catalogue(bytes: bytes, count: count).photos
  }

  /// A record that makes no sense is left out and counted, so one odd file
  /// does not hide every other.
  static func catalogue(bytes: [UInt8], count: Int) throws -> DJICatalogue {
    let found = starts(in: bytes)
    guard (1...4096).contains(count), !found.isEmpty else {
      throw DJIFailure.message("None of the drone\u{2019}s photo records could be read.")
    }
    let starts = found + [bytes.count]
    let records = zip(starts, starts.dropFirst()).map { Array(bytes[$0..<$1]) }
    var handles: Set<UInt32> = []
    var unnamedHandles: Set<UInt32> = []
    var photos: [String: DJIPhoto] = [:]
    var videos: [String: DJIVideo] = [:]
    var panoramas: [DJIListedPanorama] = []
    var unread: [[UInt8]] = []
    var unreadVideos = 0
    var kinds: [String: Int] = [:]
    for record in records {
      let handle = record.u32(8)
      let hasHandle = handle != 0 && handle >> 30 <= 2
      let place = path(in: record)
      // A panorama the drone has not made a picture of has no file to name.
      if hasHandle, let place, let panorama = DJIListedPanorama(original: place.path) {
        handles.insert(handle)
        kinds["\(handle >> 30):\(record[16]).PANORAMA", default: 0] += 1
        panoramas.append(panorama)
        continue
      }
      guard hasHandle, let (path, end) = place,
        let ending = ending(of: path, after: end, in: record)
      else {
        if hasHandle { unnamedHandles.insert(handle) }
        if record[16] == video, place != nil {
          unreadVideos += 1
          if hasHandle { handles.insert(handle) }
        }
        unread.append(record)
        continue
      }
      handles.insert(handle)
      kinds["\(handle >> 30):\(record[16]).\(ending.uppercased())", default: 0] += 1
      guard let format = DJIFileFormat(rawValue: ending.uppercased()) else { continue }
      if format.isVideo {
        let video = DJIVideo(
          handle: handle, path: "\(path).\(ending)", bytes: Int64(record.u32(4)),
          seconds: Int(record.u16(12)), picture: picture(in: record))
        videos[video.id] = video
        continue
      }
      let photo = DJIPhoto(
        id: handle, listedBytes: record.u32(4), originalPath: "\(path).\(ending)", format: format)
      // Type 4 is a panorama's finished JPEG.
      if record[16] == 4, format == .jpeg {
        panoramas.append(DJIListedPanorama(finished: photo))
        guard panoramas.last?.folder == nil else { continue }
      }
      if photo.listedBytes > 0 { photos[photo.id] = photo } else { unread.append(record) }
    }
    return DJICatalogue(
      photos: photos.values.sorted { $0.path > $1.path },
      videos: videos.values.sorted { $0.path > $1.path }, panoramas: panoramas,
      recordCount: count,
      // The next page starts at the lowest handle, so a wrong one would skip
      // the photos between.
      handles: handles.isEmpty ? unnamedHandles : handles,
      unreadCount: max(unread.count, count - (records.count - unread.count)),
      unreadVideos: unreadVideos, unreadSample: unread.first, kinds: kinds)
  }

  static func starts(in bytes: [UInt8]) -> [Int] { anchors(in: bytes).map { $0 - anchorOffset } }

  static func holdsRecords(_ bytes: [UInt8]) -> Bool { !anchors(in: bytes).isEmpty }

  private static let anchorOffset = 18
  private static let video: UInt8 = 3

  /// A size or a handle can hold the same two bytes, but no path follows it.
  private static func anchors(in bytes: [UInt8]) -> [Int] {
    (0..<max(0, bytes.count - 1)).filter {
      $0 >= anchorOffset && bytes[$0] == 0x19 && bytes[$0 + 1] == 6 && pathFollows($0, in: bytes)
    }
  }

  private static func pathFollows(_ anchor: Int, in bytes: [UInt8]) -> Bool {
    let path = anchor + 7
    return path + 11 <= bytes.count && bytes[path] == 0x1a
      && Array(bytes[(path + 2)..<(path + 6)]) == [0, 0, 0, 1]
      && Array(bytes[(path + 6)..<(path + 11)]) == Array("DCIM/".utf8)
  }

  /// The path after the record's anchor, and where it ends.
  private static func path(in record: [UInt8]) -> (path: String, end: Int)? {
    let start = anchorOffset + 7
    guard record.count > start + 1 else { return nil }
    let end = start + Int(record[start + 1])
    guard end > start + 6, end <= record.count,
      let path = String(bytes: record[(start + 6)..<end], encoding: .ascii),
      safe(path, path: true), path.split(separator: "/").count >= 3
    else { return nil }
    return (path, end)
  }

  /// The ending of the file at `path`: the DNG's when a photo was kept as both.
  /// Anything later may be a damaged neighbour's.
  private static func ending(of path: String, after end: Int, in record: [UInt8]) -> String? {
    let stem = URL(fileURLWithPath: path).lastPathComponent
    let endings = (end..<max(end, record.count - 1)).compactMap { i -> String? in
      let nameEnd = i + 2 + Int(record[i + 1])
      guard record[i] == 0x0d, nameEnd <= record.count,
        let value = String(bytes: record[(i + 2)..<nameEnd], encoding: .ascii),
        safe(value, path: false)
      else { return nil }
      let file = URL(fileURLWithPath: value)
      return file.deletingPathExtension().lastPathComponent == stem
        && (2...5).contains(file.pathExtension.count) ? file.pathExtension : nil
    }
    return endings.first { $0.uppercased() == "DNG" } ?? endings.first
  }

  /// Where the file holds a picture the size of a phone's screen: after two
  /// sizes come two places, the smaller picture's first.
  private static func picture(in record: [UInt8]) -> Range<Int64>? {
    guard let tag = pictures(in: record), tag + 29 <= record.count,
      record.u32(tag + 1) == 28
    else { return nil }
    let count = Int64(record.u32(tag + 9))
    let place = UInt64(record.u32(tag + 21)) | UInt64(record.u32(tag + 25)) << 32
    guard (1...mostPictureBytes).contains(count), place > 0, place < 1 << 48 else { return nil }
    return Int64(place)..<(Int64(place) + count)
  }

  private static let mostPictureBytes: Int64 = 4 * 1024 * 1024

  /// Follows the record's tags to the one that places its pictures.
  private static func pictures(in record: [UInt8]) -> Int? {
    var tag = anchorOffset + 7
    while tag + 5 <= record.count {
      if record[tag] == 0x1d { return tag }
      let length =
        switch record[tag] {
        case 0x03, 0x07, 0x0c, 0x13: 2
        case 0x12: 3
        case 0x05: 4
        case 0x01, 0x02, 0x16: 5
        case 0x04, 0x1c, 0x2c: 6
        case 0x0f: 9
        case 0x0a: 11
        case 0x11: 13
        case 0x1f: 17
        case 0x10: 18
        case 0x0d: 2 + Int(record[tag + 1])
        default: 1 + Int(record.u32(tag + 1))
        }
      tag += length
    }
    return nil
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
}
