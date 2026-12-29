import XCTest

@testable import MapleCanvasUI

/// Preview's still lies on the same whole pixels as the editor's canvas.
final class PixelSnapTests: XCTestCase {
  func testEveryEdgeLandsOnAWholePixel() {
    let frame = CGRect(x: 0, y: 285.4, width: 402, height: 303.27)
    let snap = PixelSnap(of: frame, size: frame.size, displayScale: 3)
    let top = frame.minY + snap.offset.height
    XCTAssertEqual(top * 3, 856, accuracy: 0.0001)
    XCTAssertEqual((top + frame.height * snap.scale.height) * 3, 1766, accuracy: 0.0001)
    XCTAssertEqual(snap.scale.width, 1, accuracy: 0.0001)
    XCTAssertEqual(snap.offset.width, 0, accuracy: 0.0001)
  }

  func testAPictureOnWholePixelsStaysAsItIs() {
    let frame = CGRect(x: 10, y: 20, width: 300, height: 200)
    let snap = PixelSnap(of: frame, size: frame.size, displayScale: 2)
    XCTAssertEqual(snap.scale, CGSize(width: 1, height: 1))
    XCTAssertEqual(snap.offset, .zero)
  }

  func testAPictureUnderAPinchIsLeftAlone() {
    let snap = PixelSnap(
      of: CGRect(x: 0.3, y: 0.3, width: 450.4, height: 300.2),
      size: CGSize(width: 300, height: 200), displayScale: 3)
    XCTAssertEqual(snap.scale, CGSize(width: 1, height: 1))
    XCTAssertEqual(snap.offset, .zero)
  }
}
