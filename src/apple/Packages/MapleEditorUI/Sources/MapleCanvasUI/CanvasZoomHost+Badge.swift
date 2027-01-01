import MapleRender
import SwiftUI

extension CanvasZoomHost {
  // MARK: - Zoom badge

  /// The zoom percentage (docs/zoom.md § Zoom Indicator), shown once the
  /// photo's real size is known and
  /// pinned to the viewport's bottom-leading corner — the `.clipped()`
  /// container above keeps it anchored to the visible canvas, not the
  /// potentially-huge image frame.
  /// Steps up past any chrome along the bottom edge (the iPhone controls)
  /// as well as by `badgeInsets`.
  func zoomBadge(clearing visible: CanvasViewportInsets) -> some View {
    #if os(iOS)
      // During an iOS pinch `pixelScale` is frozen (the zoom is a compositor
      // transform), so read the live factor; macOS updates pixelScale live.
      let scale = liveZoomScale ?? controller.effectivePixelScale
    #else
      let scale = controller.effectivePixelScale
    #endif
    return CanvasZoomBadge(
      scale: scale,
      canvasReady: canvasReady && !controller.isZoomLocked,
      nextStop: controller.nextZoomStop,
      onAdvance: { controller.advanceZoomStop() }
    )
    .padding(
      EdgeInsets(
        top: badgeInsets.top, leading: badgeInsets.leading,
        bottom: max(badgeInsets.bottom, visible.bottom), trailing: badgeInsets.trailing))
    // A stand-in extent's percentage would change when the real size lands.
    .opacity(controller.provisionalImageSize == nil ? 1 : 0)
    .allowsHitTesting(controller.provisionalImageSize == nil)
    .accessibilityHidden(controller.provisionalImageSize != nil)
  }
}
