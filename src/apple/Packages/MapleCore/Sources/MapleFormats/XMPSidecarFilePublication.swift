import Darwin
import Foundation

/// Atomic sidecar publication shared by every local XMP writer. A durable
/// publish fully synchronizes the staged bytes before rename, then synchronizes
/// the parent directory and flushes the drive again after publication. Volumes
/// without F_FULLFSYNC support fail confirmation rather than silently weakening
/// the guarantee; network volumes fall back to fsync, and unsupported directory
/// fsync remains a volume limitation.
package enum XMPSidecarFilePublication {
  package typealias ReplaceDestination = (_ destination: URL, _ staged: URL) throws -> Void

  package static func publish(_ xml: String, at destination: URL, durable: Bool) throws {
    try publish(xml, at: destination, durable: durable, replacing: replaceDestination)
  }

  package static func publish(
    _ xml: String, at destination: URL, durable: Bool, replacing replace: ReplaceDestination
  ) throws {
    guard let data = xml.data(using: .utf8) else {
      throw XMPStoreError.encodingError
    }
    let stagedURL = stagingURL(for: destination)
    try data.write(to: stagedURL, options: .atomic)
    do {
      if durable { try synchronizeFile(stagedURL) }
      try replace(destination, stagedURL)
    } catch {
      try? FileManager.default.removeItem(at: stagedURL)
      throw error
    }
    if durable {
      try synchronizeDirectory(destination.deletingLastPathComponent())
      try synchronizeFile(destination)
    }
  }

  /// A sidecar already holding the expected bytes may still be undurable
  /// (restored, copied, or published without fsync). Reconfirm it in place.
  /// Also confirms idempotent workflow publications before acknowledging them.
  static func confirmExisting(_ xml: String, at destination: URL) throws {
    let handle = try FileHandle(forReadingFrom: destination)
    defer { try? handle.close() }
    let published = try handle.readToEnd() ?? Data()
    guard published == Data(xml.utf8) else {
      throw XMPStoreError.publishedContentMismatch(destination)
    }
    try synchronize(descriptor: handle.fileDescriptor)
    try synchronizeDirectory(destination.deletingLastPathComponent())
    try synchronize(descriptor: handle.fileDescriptor)
  }

  static func stagingURL(for destination: URL) -> URL {
    destination.deletingLastPathComponent()
      .appendingPathComponent(".\(destination.lastPathComponent).tmp")
  }

  private static func replaceDestination(_ destination: URL, with staged: URL) throws {
    if FileManager.default.fileExists(atPath: destination.path) {
      _ = try FileManager.default.replaceItemAt(destination, withItemAt: staged)
    } else {
      try FileManager.default.moveItem(at: staged, to: destination)
    }
  }

  private static func synchronizeFile(_ url: URL) throws {
    let handle = try FileHandle(forWritingTo: url)
    defer { try? handle.close() }
    try synchronize(descriptor: handle.fileDescriptor)
  }

  /// Runs after the rename has already published the sidecar, so a volume
  /// that cannot fsync a directory (network mounts, FAT cards) must not turn a
  /// landed save into a reported failure.
  private static func synchronizeDirectory(_ directory: URL) throws {
    let descriptor = open(directory.path, O_RDONLY | O_DIRECTORY)
    guard descriptor >= 0 else { throw posixError() }
    defer { close(descriptor) }
    guard fsync(descriptor) == 0 || errno == ENOTSUP || errno == EINVAL else {
      throw posixError()
    }
  }

  private static func synchronize(descriptor: Int32) throws {
    guard fcntl(descriptor, F_FULLFSYNC) != 0 else { return }
    let fullFlushErrno = errno
    guard
      fallsBackToFsync(fullFlushErrno: fullFlushErrno, onLocalVolume: isLocalVolume(descriptor))
    else { throw POSIXError(POSIXErrorCode(rawValue: fullFlushErrno) ?? .EIO) }
    guard fsync(descriptor) == 0 else { throw posixError() }
  }

  /// smbfs refuses F_FULLFSYNC with ENOTSUP (#6476). A client cannot flush a
  /// server's drive cache anyway; fsync there sends the protocol flush (SMB2
  /// FLUSH), the strongest guarantee a network volume offers. Local media that
  /// refuse a full flush still cannot acknowledge a strict save.
  static func fallsBackToFsync(fullFlushErrno: Int32, onLocalVolume: Bool) -> Bool {
    fullFlushErrno == ENOTSUP && !onLocalVolume
  }

  private static func isLocalVolume(_ descriptor: Int32) -> Bool {
    var volume = statfs()
    guard fstatfs(descriptor, &volume) == 0 else { return true }
    return volume.f_flags & UInt32(MNT_LOCAL) != 0
  }

  private static func posixError() -> POSIXError {
    POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
  }
}
