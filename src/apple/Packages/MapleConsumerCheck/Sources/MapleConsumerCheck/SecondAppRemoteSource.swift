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

  public init(account: String, photos: [String: Data]) {
    self.account = account
    self.photos = photos
  }

  public nonisolated var listedProvenance: AssetRef.ThumbnailProvenance? {
    .remote(origin: account)
  }

  public nonisolated func hostReference(for ref: ImageRef) -> (any Hashable & Sendable)? {
    Int(ref.id).map { SecondAppAssetReference(account: account, serverID: $0) }
  }

  public func images() async throws -> [ImageRef] {
    photos.keys.sorted().map { ImageRef(id: $0, displayName: "\($0).dng") }
  }

  public func thumb(for ref: ImageRef) async throws -> Data? { nil }

  public func preview(for ref: ImageRef) async throws -> Data? { nil }

  public func rawBytes(for ref: ImageRef) async throws -> Data {
    guard let bytes = photos[ref.id] else { throw ImageSourceError.notFound(ref.displayName) }
    return bytes
  }

  public func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {
    throw ImageSourceError.notFound(ref.displayName)
  }
}
