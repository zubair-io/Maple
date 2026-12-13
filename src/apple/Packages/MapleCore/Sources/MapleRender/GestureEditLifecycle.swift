// GestureEditLifecycle.swift — one gesture, one open edit, closed exactly once.
//
// A drag overlay opens an edit transaction (or a brush stroke) when the
// pointer first lands and closes it when the gesture ends. SwiftUI never
// calls `.onEnded` for a gesture the system cancels (an edge swipe, an
// incoming call, a second finger turning the drag into a pinch), so the
// overlays also close the edit when their `@GestureState` flag drops back
// to its initial value. Both paths reach this one bookkeeper, so a
// release followed by that reset closes the edit once, and a gesture that
// never opened one closes nothing — it never ends someone else's edit.

/// Tracks whether the gesture in flight has opened its edit.
public struct GestureEditLifecycle {
  /// True from `begin` to `finish`.
  public private(set) var isOpen = false

  public init() {}

  /// Run `open` if this gesture has not opened its edit yet. Returns
  /// whether it ran.
  @discardableResult
  public mutating func begin(_ open: () -> Void) -> Bool {
    guard !isOpen else { return false }
    isOpen = true
    open()
    return true
  }

  /// Run `close` if the gesture opened an edit that is still open, for a
  /// normal release and for a cancellation alike. Returns whether it ran.
  @discardableResult
  public mutating func finish(_ close: () -> Void) -> Bool {
    guard isOpen else { return false }
    isOpen = false
    close()
    return true
  }
}
