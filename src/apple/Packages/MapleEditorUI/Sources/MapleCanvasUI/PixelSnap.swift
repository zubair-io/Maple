// PixelSnap.swift — moves a picture's edges to the nearest whole pixels.

import CoreGraphics

/// The system rounds the frame of a hosted view, the editor's canvas among
/// them, to whole pixels; a SwiftUI image is drawn where the layout puts it.
public struct PixelSnap: Equatable, Sendable {
  /// About the frame's top-left corner, before `offset`.
  public let scale: CGSize
  public let offset: CGSize

  /// `size` is the picture's own; while a pinch or a settle scales `frame`
  /// away from it, the picture is moving and is left alone.
  public init(of frame: CGRect, size: CGSize, displayScale: CGFloat) {
    guard displayScale > 0, size.width * displayScale >= 1, size.height * displayScale >= 1,
      abs(frame.width - size.width) < 0.01, abs(frame.height - size.height) < 0.01
    else {
      scale = CGSize(width: 1, height: 1)
      offset = .zero
      return
    }
    func whole(_ value: CGFloat) -> CGFloat { (value * displayScale).rounded() / displayScale }
    let (left, top) = (whole(frame.minX), whole(frame.minY))
    scale = CGSize(
      width: (whole(frame.maxX) - left) / frame.width,
      height: (whole(frame.maxY) - top) / frame.height)
    offset = CGSize(width: left - frame.minX, height: top - frame.minY)
  }
}
