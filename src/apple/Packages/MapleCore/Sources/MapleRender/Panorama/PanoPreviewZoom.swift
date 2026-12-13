// PanoPreviewZoom.swift — Zoom and pan of the panorama seam editor's preview.
//
// The preview is drawn at "fit" (scale 1, filling its frame). Zooming scales it
// about a point of the frame and pans it, but never lets the scaled preview
// leave its frame. A pointer location in the frame maps back to the point of
// the unzoomed preview underneath it, so a rectangle drawn at any zoom lands
// on the same canvas pixels.

import CoreGraphics

/// Scale and offset of a preview inside its frame. A point `u` of the unzoomed
/// preview shows at `u * scale + offset` in the frame (origin top left).
public struct PanoPreviewZoom: Sendable, Equatable {
  public static let minScale: CGFloat = 1
  public static let maxScale: CGFloat = 8
  /// A zoom below this scale snaps back to fit when a gesture ends.
  public static let snapScale: CGFloat = 1.05

  public private(set) var scale: CGFloat
  public private(set) var offset: CGPoint

  /// Fit: the whole preview, no pan.
  public init() {
    scale = Self.minScale
    offset = .zero
  }

  public var isZoomed: Bool { scale > Self.minScale }

  /// The zoom as a whole percentage of fit, e.g. 250.
  public var percent: Int { Int((scale * 100).rounded()) }

  /// The point of the unzoomed preview under `point` of the frame.
  public func unzoomed(_ point: CGPoint) -> CGPoint {
    CGPoint(x: (point.x - offset.x) / scale, y: (point.y - offset.y) / scale)
  }

  /// This zoom with its scale multiplied by `factor` (clamped to 1...8), the
  /// point of the preview under `point` staying under `point`.
  public func zoomed(by factor: CGFloat, about point: CGPoint, in frame: CGSize) -> Self {
    pinched(from: self, magnification: factor, startCentroid: point, centroid: point, in: frame)
  }

  /// This zoom moved by `delta` frame points, kept inside the frame.
  public func panned(by delta: CGSize, in frame: CGSize) -> Self {
    var next = self
    next.offset = Self.clamped(
      CGPoint(x: offset.x + delta.width, y: offset.y + delta.height), scale: scale, in: frame)
    return next
  }

  /// The zoom of a pinch that began at `start`: scaled by `magnification`
  /// (cumulative since the pinch began) about the point that was under
  /// `startCentroid`, which follows the fingers to `centroid`. A pinch that
  /// also moves therefore pans.
  public func pinched(
    from start: Self, magnification: CGFloat, startCentroid: CGPoint, centroid: CGPoint,
    in frame: CGSize
  ) -> Self {
    let anchor = start.unzoomed(startCentroid)
    var next = Self()
    next.scale = min(Self.maxScale, max(Self.minScale, start.scale * magnification))
    next.offset = Self.clamped(
      CGPoint(x: centroid.x - anchor.x * next.scale, y: centroid.y - anchor.y * next.scale),
      scale: next.scale, in: frame)
    return next
  }

  /// This zoom, or fit when it is almost fit.
  public func snapped() -> Self {
    scale < Self.snapScale ? Self() : self
  }

  /// This zoom with its offset kept inside `frame` (after the frame resizes).
  public func clamped(in frame: CGSize) -> Self {
    var next = self
    next.offset = Self.clamped(offset, scale: scale, in: frame)
    return next
  }

  /// The scaled preview spans `frame * scale`; its offset runs from 0 (left
  /// and top edges flush) down to `frame * (1 - scale)` (right and bottom
  /// edges flush).
  private static func clamped(_ offset: CGPoint, scale: CGFloat, in frame: CGSize) -> CGPoint {
    CGPoint(
      x: min(0, max(frame.width * (1 - scale), offset.x)),
      y: min(0, max(frame.height * (1 - scale), offset.y)))
  }
}
