// EditorCanvasSeed.swift — the image drawn as the editor canvas before its
// first real frame (#5731, #5755, #5758). Until real pixels land the GPU
// canvas draws the seed as its placeholder, in the photo's frame and laid out
// at the seed's aspect, so a gesture on it survives the real size landing
// (#5755) and the first render changes only the pixels (#5758).

import CoreGraphics
import Foundation

public enum EditorCanvasSeed {
  /// The canvas draws the seed at the photo's rect, so it is offered only
  /// until real pixels are on screen.
  public static func isVisible(showingOriginal: Bool, hasOnscreenFrame: Bool) -> Bool {
    !showingOriginal && !hasOnscreenFrame
  }

  /// No photo's pixel size is known before its original decodes, so the
  /// seed lays the canvas out at its own aspect and this long edge (#5755).
  /// Large enough that the 100% stop and a double-tap zoom in from fit on
  /// any screen, as they do on a real photo; the real size then replaces it
  /// with the on-screen rect kept.
  public static let provisionalLongEdge: CGFloat = 8192

  /// The stand-in extent for a seed image of `pixelSize`; `nil` for an
  /// empty image.
  public static func provisionalImageSize(forSeedOfPixelSize pixelSize: CGSize) -> CGSize? {
    guard pixelSize.width > 0, pixelSize.height > 0 else { return nil }
    let scale = provisionalLongEdge / max(pixelSize.width, pixelSize.height)
    return CGSize(width: pixelSize.width * scale, height: pixelSize.height * scale)
  }
}
