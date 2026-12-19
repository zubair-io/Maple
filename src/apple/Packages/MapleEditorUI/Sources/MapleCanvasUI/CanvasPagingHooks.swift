// CanvasPagingHooks.swift — what a pager hosting `CanvasZoomHost` hears of its
// drags (#5762): each frame with the part the photo's pan did not take, and
// the release with where a flick would carry it.

import CoreGraphics

public struct CanvasPagingHooks {
  public struct Frame {
    /// In global space, so a canvas moved by the pull-down reads the finger.
    public let translation: CGSize
    /// The horizontal drag the photo's pan did not take (`CanvasDragOverflow`).
    public let unabsorbed: CGFloat
    /// The photo is larger than fit; at fit or below it can still be pulled down.
    public let isZoomedIn: Bool
    /// Two fingers on the canvas are a pinch, never a pull.
    public let isPinching: Bool

    public init(translation: CGSize, unabsorbed: CGFloat, isZoomedIn: Bool, isPinching: Bool) {
      self.translation = translation
      self.unabsorbed = unabsorbed
      self.isZoomedIn = isZoomedIn
      self.isPinching = isPinching
    }
  }

  public struct Release {
    public let frame: Frame
    /// `unabsorbed` plus the flick's predicted further travel.
    public let predictedUnabsorbed: CGFloat
    public let velocity: CGSize
    /// The photo's rect at rest, in the canvas's own coordinates.
    public let shownRect: CGRect?

    public init(frame: Frame, predictedUnabsorbed: CGFloat, velocity: CGSize, shownRect: CGRect?) {
      self.frame = frame
      self.predictedUnabsorbed = predictedUnabsorbed
      self.velocity = velocity
      self.shownRect = shownRect
    }
  }

  public var changed: (Frame) -> Void
  public var ended: (Release) -> Void
  /// The drag ended without a release (a system gesture took the touch).
  public var cancelled: () -> Void

  public init(
    changed: @escaping (Frame) -> Void,
    ended: @escaping (Release) -> Void,
    cancelled: @escaping () -> Void
  ) {
    self.changed = changed
    self.ended = ended
    self.cancelled = cancelled
  }
}
