// EditorSeed+VM.swift — where the editor's seed thumbnail comes
// from (#2374). No SwiftUI: this is the unit-testable half of
// `EditorSeedLoader`, per the view-model split in pattern #192.

import CoreGraphics
import MapleLibraryUI
import MapleCanvasUI
import Foundation
import MapleCore

enum EditorSeedVM {
  /// The asset's existing thumbnail bytes, decoded, through the same
  /// `ThumbnailProvider` route the grid, filmstrip and Preview use.
  /// A miss simply leaves the canvas as it was: the seed is an enhancement,
  /// never a gate.
  static func load(asset: AssetRef, source: (any ImageSource)?) async -> CGImage? {
    let key = await decodeKey(for: asset)
    let data = await bytes(for: asset, source: source)
    return await ThumbnailDecoder.image(for: data, key: key)
  }

  static func bytes(for asset: AssetRef, source: (any ImageSource)?) async -> Data? {
    await ThumbnailProvider.local()
      .thumbnail(for: PreviewViewVM.thumbnailSource(for: asset, source: source))
  }

  /// The display-resolution still Preview shows, for assets with no local
  /// file (PhotoKit, SMB): those sit behind a byte read with no other seed,
  /// while local files already get
  /// cached and embedded previews from the session. Decoded unmemoized,
  /// like Preview's own display tier.
  static func loadDisplayPreview(asset: AssetRef, source: (any ImageSource)?) async -> CGImage? {
    guard asset.primaryURL == nil else { return nil }
    let route = PreviewViewVM.thumbnailSource(for: asset, source: source)
    guard case .local = route else { return nil }
    guard let data = await ThumbnailProvider.local().preview(for: route) else { return nil }
    return await ThumbnailDecoder.decodeFull(data)
  }

  /// The decoded-bitmap cache key. Deliberately the SAME key
  /// `AsyncThumbnail` uses, not a seed-private one: Preview and the
  /// filmstrip paint this asset immediately before the editor opens, so
  /// sharing the key turns the seed into a cache hit on an already-decoded
  /// bitmap instead of a second decode of identical bytes under a second
  /// entry.
  @MainActor static func decodeKey(for asset: AssetRef) async -> String {
    await DevelopedImageRevision.shared.decodedKeyAsync(
      for: asset.stableID ?? asset.id.uuidString, source: .local(asset, source: nil),
      priority: .interactive)
  }
}
