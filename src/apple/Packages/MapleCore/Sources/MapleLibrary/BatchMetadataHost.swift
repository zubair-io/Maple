import Foundation

/// Batch metadata for photos only the host app can reach, such as photos on
/// its own server. Maple reads and merges file and Photos library sidecars
/// itself and asks the host for the photos it says it handles.
public struct BatchMetadataHost: Sendable {
  /// Whether the host reads and writes this photo's metadata.
  public let handles: @Sendable (AssetRef) -> Bool
  /// The photo's Primary sidecar as it is now; `nil` when it has none. A
  /// photo that cannot be read throws, and is never taken for one without
  /// metadata.
  public let readSidecar: @Sendable (AssetRef) async throws -> String?
  /// Writes only the touched fields into each photo's Primary sidecar and
  /// keeps everything else in it. Returns the photos it could not write and
  /// why; every photo left out of the answer was written.
  public let write: @Sendable ([AssetRef], TouchedMetadata) async -> [AssetRef.ID: any Error]

  public init(
    handles: @escaping @Sendable (AssetRef) -> Bool,
    readSidecar: @escaping @Sendable (AssetRef) async throws -> String?,
    write: @escaping @Sendable ([AssetRef], TouchedMetadata) async -> [AssetRef.ID: any Error]
  ) {
    self.handles = handles
    self.readSidecar = readSidecar
    self.write = write
  }
}

/// A photo batch metadata could not read or write, and why.
public struct BatchMetadataFailure: Identifiable {
  public let asset: AssetRef
  public let error: any Error
  public var id: AssetRef.ID { asset.id }

  /// "name: reason" for each photo up to `limit`, then how many more.
  public static func summary(_ failures: [BatchMetadataFailure], limit: Int = 5) -> String {
    var lines = failures.prefix(limit).map {
      "\($0.asset.displayName): \($0.error.localizedDescription)"
    }
    if failures.count > limit { lines.append("And \(failures.count - limit) more.") }
    return lines.joined(separator: "\n")
  }
}
