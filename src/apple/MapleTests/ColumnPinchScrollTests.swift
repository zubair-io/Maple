#if os(iOS)
  import SwiftUI
  import XCTest

  @testable import MapleLibraryUI

  /// #6898: where a finished pinch leaves the scroll view, under a top bar.
  final class ColumnPinchScrollTests: XCTestCase {
    private let grid = LibraryGridZoom.Geometry(width: 378, count: 60)

    private func box(offset: CGFloat, contentHeight: CGFloat) -> ScrollGeometryBox {
      let box = ScrollGeometryBox()
      box.geometry = ScrollGeometry(
        contentOffset: CGPoint(x: 0, y: offset),
        contentSize: CGSize(width: 382, height: contentHeight),
        contentInsets: EdgeInsets(top: 82, leading: 0, bottom: 34, trailing: 0),
        containerSize: CGSize(width: 382, height: 562))
      return box
    }

    func testHandingBackCountsFromTheContentsTop() {
      let scrolled = box(offset: 418, contentHeight: 4_000)
      XCTAssertEqual(scrolled.position(movingPhotosBy: 0), 500, "no shift, no jump")
      XCTAssertEqual(scrolled.position(movingPhotosBy: -120), 620)
      XCTAssertEqual(box(offset: -82, contentHeight: 4_000).position(movingPhotosBy: 0), 0)
    }

    func testRoomEndsWhereTheScrollViewDoes() {
      let top = box(offset: -82, contentHeight: 4_000)
        .room(geometry: grid, baseColumns: 3, targetColumns: 3)
      XCTAssertEqual(top.up, 0)
      XCTAssertEqual(top.down, 4_000 - 562)
      let bottom = box(offset: 4_000 - 562 - 82, contentHeight: 4_000)
        .room(geometry: grid, baseColumns: 3, targetColumns: 3)
      XCTAssertEqual(bottom.down, 0)
      XCTAssertEqual(bottom.forced, 0)
    }

    func testAShorterTierPullsTheEndOfTheGridUp() {
      let room = box(offset: 4_000 - 562 - 82, contentHeight: 4_000)
        .room(geometry: grid, baseColumns: 2, targetColumns: 3)
      XCTAssertEqual(room.forced, -grid.heightDelta(from: 2, to: 3), accuracy: 0.001)
      XCTAssertGreaterThan(room.forced, 0)
      XCTAssertEqual(room.down, 0)
    }
  }
#endif
