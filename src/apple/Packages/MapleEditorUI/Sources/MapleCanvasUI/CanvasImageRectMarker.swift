import SwiftUI

/// A 0×0 marker carrying the photo's rect as text (#2288); see
/// `FullImageViewVM.imageRectAccessibilityValue`. Its own view, so the text is
/// written only when the rect changes, not on every step of a slider.
struct CanvasImageRectMarker: View {
  let containerSize: CGSize
  let imageSize: CGSize
  let panOffset: CGSize
  var describe = FullImageViewVM.imageRectAccessibilityValue

  var body: some View {
    Color.clear.frame(width: 0, height: 0)
      .accessibilityElement(children: .ignore)
      .accessibilityLabel("Editor canvas image rect")
      .accessibilityIdentifier("canvas-image-rect")
      .accessibilityValue(describe(containerSize, imageSize, panOffset))
  }
}
