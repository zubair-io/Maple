// SecondAppStackedPair.swift — a RAW and its JPEG on the second app's server,
// shown as one tile. The JPEG is named by the app's own reference, which the
// app reads back when it renames, moves or trashes the pair.

import Foundation
import MapleLibrary

extension SecondAppRemoteSource {
  public nonisolated func stackedPair(
    raw: SecondAppAssetReference, jpeg: SecondAppAssetReference, stem: String
  ) -> AssetRef {
    AssetRef(
      displayName: "\(stem).dng",
      hintExtension: "dng",
      stableID: String(raw.serverID),
      thumbnailProvenance: listedProvenance,
      hostReference: raw,
      stack: RawJpegStack(
        primary: .init(name: "\(stem).dng", size: nil),
        companion: .init(name: "\(stem).jpg", size: nil),
        location: .host(.init(jpeg))),
      bytesProvider: { [self] in
        try await rawBytes(for: ImageRef(id: String(raw.serverID), displayName: "\(stem).dng"))
      })
  }
}
