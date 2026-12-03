// SecondAppRemoteSource.swift — a library that lives on the second app's own
// server. Maple knows nothing about that server: the source tags what it
// lists as remote and attaches its own reference to each asset.

import Foundation
import MapleLibrary

/// What the second app needs to find one of its photos on its server again.
public struct SecondAppAssetReference: Hashable, Sendable {
  public let account: String
  public let serverID: Int

  public init(account: String, serverID: Int) {
    self.account = account
    self.serverID = serverID
  }
}

public actor SecondAppRemoteSource: ImageSource {
  public nonisolated let account: String
  private let photos: [String: Data]
  private let thumbnailStamps = Stamps()
  private var namesOnServer: Set<String> = []
  public private(set) var thumbnailRequests = 0

  public init(account: String, photos: [String: Data], namesOnServer: Set<String> = []) {
    self.account = account
    self.photos = photos
    self.namesOnServer = namesOnServer
  }

  /// The server's own stamp for a photo's thumbnail: it changes when the
  /// server renders that thumbnail again.
  public nonisolated func serverRenderedThumbnail(of id: String, stamp: String) {
    thumbnailStamps.set(stamp, for: id)
  }

  public nonisolated func thumbnailChangeToken(for ref: ImageRef) -> String? {
    thumbnailStamps.stamp(for: ref.id)
  }

  public nonisolated var thumbnailsWaitOnNetwork: Bool { true }

  public nonisolated var listedProvenance: AssetRef.ThumbnailProvenance? {
    .remote(origin: account)
  }

  public nonisolated func hostReference(for ref: ImageRef) -> (any Hashable & Sendable)? {
    Int(ref.id).map { SecondAppAssetReference(account: account, serverID: $0) }
  }

  public func images() async throws -> [ImageRef] {
    photos.keys.sorted().map { ImageRef(id: $0, displayName: "\($0).dng") }
  }

  public func thumb(for ref: ImageRef) async throws -> Data? {
    thumbnailRequests += 1
    return Data("thumbnail \(thumbnailRequests) of \(ref.id)".utf8)
  }

  public func preview(for ref: ImageRef) async throws -> Data? { nil }

  public func rawBytes(for ref: ImageRef) async throws -> Data {
    guard let bytes = photos[ref.id] else { throw ImageSourceError.notFound(ref.displayName) }
    return bytes
  }

  public func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {
    throw ImageSourceError.notFound(ref.displayName)
  }
}

/// The second app's server renames its own files. It renders each name from
/// the batch's template and numbering, and a name already taken on the server
/// is skipped or numbered, as the collision choice says.
extension SecondAppRemoteSource: SourceFileOperations {
  private func rendered(_ batch: SourceRenameBatch) -> [String] {
    batch.assets.indices.map { index in
      let number = String(batch.sequenceStart + index)
      let padded =
        String(repeating: "0", count: max(0, batch.sequencePadWidth - number.count)) + number
      return batch.template
        .replacingOccurrences(of: "{n}", with: padded)
        .replacingOccurrences(of: "{ext}", with: "dng")
    }
  }

  public func previewRename(_ batch: SourceRenameBatch) async -> [BatchRenamePreviewItem] {
    zip(batch.assets, rendered(batch)).map {
      BatchRenamePreviewItem(id: $0.id, oldFilename: $0.displayName, newFilename: $1)
    }
  }

  public func rename(_ batch: SourceRenameBatch) async -> [BatchRenameApplyResult] {
    zip(batch.assets, rendered(batch)).map { asset, name in
      let taken = namesOnServer.contains(name)
      let outcome: BatchRenameItemOutcome =
        switch (taken, batch.collision) {
        case (false, _), (true, .replace): .renamed(newFilename: name)
        case (true, .skip): .skipped(reason: "\(name) already exists on the server.")
        case (true, .autoSuffix): .renamed(newFilename: "copy of \(name)")
        }
      if case .renamed(let final) = outcome { namesOnServer.insert(final) }
      return BatchRenameApplyResult(id: asset.id, oldFilename: asset.displayName, outcome: outcome)
    }
  }
}

private final class Stamps: @unchecked Sendable {
  private let lock = NSLock()
  private var stamps: [String: String] = [:]

  func stamp(for id: String) -> String? { lock.withLock { stamps[id] } }
  func set(_ stamp: String, for id: String) { lock.withLock { stamps[id] = stamp } }
}
