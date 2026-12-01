import CoreImage
import SwiftUI

/// Places a small native-resolution patch inside the full-image canvas leaf.
/// `sourceRect` is top-left-oriented source geometry, matching the zoom
/// controller; SwiftUI's geometry is top-left-oriented too, so placement is a
/// direct normalized mapping. The parent host clips this leaf to the viewport.
public struct NativeDetailOverlay: View {
  let image: CIImage
  let sourceRect: CGRect
  let sourceSize: CGSize

  public init(image: CIImage, sourceRect: CGRect, sourceSize: CGSize) {
    self.image = image
    self.sourceRect = sourceRect
    self.sourceSize = sourceSize
  }

  public var body: some View {
    GeometryReader { geometry in
      let size = geometry.size
      let width = size.width * sourceRect.width / sourceSize.width
      let height = size.height * sourceRect.height / sourceSize.height
      let centerX = size.width * sourceRect.midX / sourceSize.width
      let centerY = size.height * sourceRect.midY / sourceSize.height

      // `.equatable()` per #2062: the plain conformance needs it to
      // actually gate `body` re-evaluation.
      CanvasImageView(image: image)
        .equatable()
        .frame(width: width, height: height)
        .position(x: centerX, y: centerY)
    }
    .allowsHitTesting(false)
    .accessibilityHidden(true)
  }
}
