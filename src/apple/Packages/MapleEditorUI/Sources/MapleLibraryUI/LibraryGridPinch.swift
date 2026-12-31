// LibraryGridPinch.swift — the pinch-to-resize session and the layout of one
// column count for the phone library grid.

#if os(iOS)
  import MapleLibrary
  import SwiftUI
  import UIKit

  // MARK: - PinchSession

  /// Everything a live pinch needs, captured when it begins.
  struct PinchSession {
    let baseColumns: Int
    /// Every tier's layout for the grid as it was when the pinch began.
    let geometry: LibraryGridZoom.Geometry
    var width: CGFloat { geometry.width }
    /// The photo under the fingers, and where inside it they landed.
    let focalIndex: Int
    let focalFraction: CGPoint
    /// That point in grid coordinates at the start — the point the overlay
    /// keeps under the fingers.
    let focalPoint: CGPoint
    /// How far from the focal photo the overlay draws cells.
    let reach: CGFloat
    var interpolation: LibraryGridZoom.Interpolation
    var nearestColumns: Int
    var lastMagnification: CGFloat
    var isSettling: Bool
    /// Set once the lazy grid has scrolled to where the overlay shows it.
    var landing: UUID?
    var hasLanded: Bool { landing != nil }
    /// How far the scroll view can still move toward its top and bottom, at
    /// the tier the blend starts from and at the one it ends on.
    var startRoom: ScrollRoom
    var scrollRoom: ScrollRoom

    /// Where the focal point sits in the blended layout.
    func focalPoint(at interpolation: LibraryGridZoom.Interpolation) -> CGPoint {
      LibraryGridZoom.point(
        in: geometry.interpolatedRect(
          index: focalIndex, from: interpolation.from, to: interpolation.to,
          progress: interpolation.progress),
        fraction: focalFraction)
    }

    /// How far down the overlay is slid so the focal photo stays put,
    /// clamped to what a real scroll could later absorb.
    func overlayShift(at interpolation: LibraryGridZoom.Interpolation) -> CGFloat {
      let wanted = focalPoint.y - focalPoint(at: interpolation).y
      let forced =
        startRoom.forced + (scrollRoom.forced - startRoom.forced) * interpolation.progress
      let least = forced > 0 ? forced : -scrollRoom.down
      return min(scrollRoom.up, max(least, wanted))
    }
  }

  /// Distance the scroll view can still travel toward each end, in points.
  struct ScrollRoom {
    let up: CGFloat
    let down: CGFloat
    /// How far up a shorter tier makes the scroll view go: its end is above
    /// where the view is now.
    let forced: CGFloat
  }

  // MARK: - ScrollGeometryBox

  /// Scroll geometry written every frame, read only when a pinch begins or
  /// settles. A class so those writes never invalidate the grid's body.
  final class ScrollGeometryBox {
    var gridFrame: CGRect = .zero
    var geometry = ScrollGeometry(
      contentOffset: .zero, contentSize: .zero, contentInsets: EdgeInsets(), containerSize: .zero)

    /// Where `ScrollPosition.scrollTo(y:)` must go to move the photos down by
    /// `shift`: it counts from the content's top, `contentOffset` from the
    /// inset one.
    func position(movingPhotosBy shift: CGFloat) -> CGFloat {
      geometry.contentOffset.y + geometry.contentInsets.top - shift
    }

    /// Room left toward the top (the offset can drop this far) and the
    /// bottom (rise this far) — the two amounts a pinch's compensation can
    /// be. `contentOffset` counts from the inset content origin, so the
    /// resting top is `-top inset`. The bottom is measured against the
    /// content height the grid will have at the pinch's TARGET tier (the
    /// live content is still laid out at the base tier): a pinch out lower
    /// in a dense grid needs room the sparser tier brings with it.
    func room(geometry grid: LibraryGridZoom.Geometry, baseColumns: Int, targetColumns: Int)
      -> ScrollRoom
    {
      let g = geometry
      let minOffset = -g.contentInsets.top
      let targetContentHeight =
        g.contentSize.height + grid.heightDelta(from: baseColumns, to: targetColumns)
      // `containerSize` leaves the insets out.
      let maxOffset = max(
        minOffset, targetContentHeight - g.contentInsets.top - g.containerSize.height)
      return ScrollRoom(
        up: max(0, g.contentOffset.y - minOffset),
        down: max(0, maxOffset - g.contentOffset.y),
        forced: max(0, g.contentOffset.y - maxOffset)
      )
    }
  }

  // MARK: - TierGridLayout

  /// Lays a run of cells (`firstIndex...`) out where one column tier has them.
  struct TierGridLayout: Layout {
    let geometry: LibraryGridZoom.Geometry
    let columns: Int
    let firstIndex: Int

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
      CGSize(width: geometry.width, height: geometry.gridHeight(columns: columns))
    }

    func placeSubviews(
      in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()
    ) {
      for (offset, subview) in subviews.enumerated() {
        let rect = geometry.cellRect(index: firstIndex + offset, columns: columns)
        subview.place(
          at: CGPoint(x: bounds.minX + rect.minX, y: bounds.minY + rect.minY),
          anchor: .topLeading,
          proposal: ProposedViewSize(width: rect.width, height: rect.height)
        )
      }
    }
  }
#endif
