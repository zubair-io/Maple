// SecondAppPanoStitcher.swift — a panorama stitch the second app runs on its
// own server. It is not sized to this device, applies no edge settings, and
// says where the server stored the result.

import Foundation
import MapleLibrary

public final class SecondAppPanoStitcher: PanoStitching {
  /// Where the second app's server put a panorama.
  public struct Stored: Sendable, Equatable {
    public let serverID: Int

    public init(serverID: Int) {
      self.serverID = serverID
    }
  }

  public init() {}

  public var runsInDeviceMemory: Bool { false }

  public var supportsEdges: Bool { false }

  public var supportsSeamEditing: Bool { false }

  public func stitch(
    assets: [AssetRef], options: PanoOptions, alignment: PanoAlignment?, maxCanvasPixels: Int?,
    progress: @escaping @MainActor (PanoStage, Double) -> Void
  ) async throws -> PanoResult {
    PanoResult(
      outputURL: URL(fileURLWithPath: "/panoramas/\(assets.count)-frames.tif"),
      reportSummary: "Stitched \(assets.count) frames on the server.",
      hostResult: Stored(serverID: 71))
  }

  public func preview(
    assets: [AssetRef], options: PanoOptions, alignment: PanoAlignment?,
    progress: @escaping @MainActor (PanoStage, Double) -> Void
  ) async throws -> PanoPreview {
    throw CancellationError()
  }

  public func cancel() {}
}
