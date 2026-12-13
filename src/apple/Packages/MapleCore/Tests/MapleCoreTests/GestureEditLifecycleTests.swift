// GestureEditLifecycleTests.swift — the bookkeeping behind the crop and
// mask overlays' drag gestures. SwiftUI cancellation itself is not
// unit-testable, so these pin the contract both paths rely on: whether the
// gesture ends or is cancelled, its edit closes once, and the next gesture
// opens a fresh one.

import XCTest

@testable import MapleCore
@testable import MapleRender

@MainActor
final class GestureEditLifecycleTests: XCTestCase {

  private final class Log {
    var opened = 0
    var closed = 0
  }

  private func drive(_ lifecycle: inout GestureEditLifecycle, _ log: Log, changes: Int) {
    for _ in 0..<changes { lifecycle.begin { log.opened += 1 } }
  }

  func testNormalDragOpensAndClosesOnce() {
    var lifecycle = GestureEditLifecycle()
    let log = Log()
    drive(&lifecycle, log, changes: 5)
    lifecycle.finish { log.closed += 1 }  // `.onEnded`
    lifecycle.finish { log.closed += 1 }  // the gesture-state reset that follows
    XCTAssertEqual(log.opened, 1)
    XCTAssertEqual(log.closed, 1)
    XCTAssertFalse(lifecycle.isOpen)
  }

  func testCancelledDragClosesOnce() {
    var lifecycle = GestureEditLifecycle()
    let log = Log()
    drive(&lifecycle, log, changes: 3)
    lifecycle.finish { log.closed += 1 }  // gesture-state reset, no `.onEnded`
    XCTAssertEqual(log.opened, 1)
    XCTAssertEqual(log.closed, 1)
  }

  func testDragAfterCancelledDragBeginsNewEdit() {
    var lifecycle = GestureEditLifecycle()
    let log = Log()
    drive(&lifecycle, log, changes: 2)
    lifecycle.finish { log.closed += 1 }  // cancelled
    drive(&lifecycle, log, changes: 2)
    lifecycle.finish { log.closed += 1 }  // ended
    XCTAssertEqual(log.opened, 2)
    XCTAssertEqual(log.closed, 2)
  }

  func testFinishWithoutBeginClosesNothing() {
    var lifecycle = GestureEditLifecycle()
    let log = Log()
    XCTAssertFalse(lifecycle.finish { log.closed += 1 })
    XCTAssertEqual(log.closed, 0)
  }

  /// The real session: a cancelled drag still records its undo entry, and
  /// the next drag records a separate one rather than merging into it.
  func testSessionRecordsOneUndoEntryPerGestureAcrossCancel() {
    let session = EditSession.preview()
    var lifecycle = GestureEditLifecycle()

    lifecycle.begin { session.beginEdit(kind: .crop, description: "Crop") }
    session.model.crop = Crop(top: 0.1, left: 0.1, bottom: 0.9, right: 0.9)
    lifecycle.finish { session.endEdit() }  // cancelled
    XCTAssertTrue(session.canUndo)

    lifecycle.begin { session.beginEdit(kind: .crop, description: "Crop") }
    session.model.crop = Crop(top: 0.2, left: 0.2, bottom: 0.8, right: 0.8)
    lifecycle.finish { session.endEdit() }  // ended

    session.undo()
    XCTAssertEqual(session.model.crop.left, 0.1, accuracy: 1e-9)
    session.undo()
    XCTAssertEqual(session.model.crop, Crop())
  }
}
