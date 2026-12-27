import Foundation

package struct PlainFileStat {
  let fileNumber: UInt64
  let size: UInt64
  let modified: Date

  private static let referenceDateOffsetSeconds = 978_307_200.0

  /// A bare `lstat` that skips the extended attributes `FileManager.attributesOfItem` reads.
  static func read(atPath path: String) -> PlainFileStat? {
    guard let info = info(atPath: path) else { return nil }
    // Going through seconds since 1970 differs from Foundation's value in the last bit for
    // about half of files, and the bit pattern is persisted in source stamps.
    let seconds = Double(info.st_mtimespec.tv_sec) - referenceDateOffsetSeconds
    let referenceInterval = seconds + Double(info.st_mtimespec.tv_nsec) / 1e9
    return PlainFileStat(
      fileNumber: UInt64(info.st_ino),
      size: UInt64(clamping: info.st_size),
      modified: Date(timeIntervalSinceReferenceDate: referenceInterval))
  }

  /// Whether the file is listed here but its bytes are still with a cloud
  /// provider; nil when there is no such file.
  static func isDataless(atPath path: String) -> Bool? {
    info(atPath: path).map { $0.st_flags & UInt32(SF_DATALESS) != 0 }
  }

  private static func info(atPath path: String) -> stat? {
    var info = stat()
    var buffer = [CChar](repeating: 0, count: Int(PATH_MAX))
    // The `fileSystemRepresentation` property raises an exception on an empty path.
    guard
      (path as NSString).getFileSystemRepresentation(&buffer, maxLength: buffer.count),
      lstat(buffer, &info) == 0
    else { return nil }
    return info
  }

  package static func modificationDate(atPath path: String) -> Date? {
    read(atPath: path)?.modified
  }
}
