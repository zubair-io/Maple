// PanoPreviewZoomTests.swift — Zoom, pan and point mapping of the seam editor preview.

import XCTest

@testable import MapleRender

final class PanoPreviewZoomTests: XCTestCase {
  private let frame = CGSize(width: 400, height: 200)

  func testFitMapsPointsToThemselves() {
    let zoom = PanoPreviewZoom()
    XCTAssertFalse(zoom.isZoomed)
    XCTAssertEqual(zoom.percent, 100)
    XCTAssertEqual(zoom.unzoomed(CGPoint(x: 120, y: 30)), CGPoint(x: 120, y: 30))
  }

  func testZoomKeepsThePointUnderThePointer() {
    let point = CGPoint(x: 300, y: 100)
    let zoom = PanoPreviewZoom().zoomed(by: 2, about: point, in: frame)
    XCTAssertEqual(zoom.scale, 2)
    XCTAssertEqual(zoom.unzoomed(point).x, 300, accuracy: 1e-9)
    XCTAssertEqual(zoom.unzoomed(point).y, 100, accuracy: 1e-9)
  }

  func testZoomAboutACornerStaysInsideTheFrame() {
    let zoom = PanoPreviewZoom().zoomed(by: 4, about: CGPoint(x: 400, y: 200), in: frame)
    XCTAssertEqual(zoom.offset, CGPoint(x: -1200, y: -600))
    XCTAssertEqual(zoom.unzoomed(CGPoint(x: 400, y: 200)), CGPoint(x: 400, y: 200))
  }

  func testScaleIsClampedToOneThroughEight() {
    let origin = CGPoint(x: 10, y: 10)
    XCTAssertEqual(PanoPreviewZoom().zoomed(by: 100, about: origin, in: frame).scale, 8)
    XCTAssertEqual(PanoPreviewZoom().zoomed(by: 0.1, about: origin, in: frame), PanoPreviewZoom())
  }

  func testPanIsClampedSoThePreviewNeverLeavesItsFrame() {
    let zoomed = PanoPreviewZoom().zoomed(by: 2, about: .zero, in: frame)
    XCTAssertEqual(zoomed.panned(by: CGSize(width: 50, height: 50), in: frame).offset, .zero)
    XCTAssertEqual(
      zoomed.panned(by: CGSize(width: -5_000, height: -5_000), in: frame).offset,
      CGPoint(x: -400, y: -200))
    XCTAssertEqual(
      zoomed.panned(by: CGSize(width: -30, height: -10), in: frame).offset,
      CGPoint(x: -30, y: -10))
  }

  func testPanAtFitDoesNothing() {
    XCTAssertEqual(
      PanoPreviewZoom().panned(by: CGSize(width: -40, height: 20), in: frame), PanoPreviewZoom())
  }

  func testPinchThatMovesAlsoPans() {
    let start = PanoPreviewZoom()
    let zoom = start.pinched(
      from: start, magnification: 2, startCentroid: CGPoint(x: 200, y: 100),
      centroid: CGPoint(x: 180, y: 90), in: frame)
    // The preview point first under (200, 100) follows the fingers to (180, 90).
    XCTAssertEqual(zoom.unzoomed(CGPoint(x: 180, y: 90)).x, 200, accuracy: 1e-9)
    XCTAssertEqual(zoom.unzoomed(CGPoint(x: 180, y: 90)).y, 100, accuracy: 1e-9)
  }

  func testPinchBuildsOnTheZoomItStartedFrom() {
    let start = PanoPreviewZoom().zoomed(by: 2, about: .zero, in: frame)
    let zoom = start.pinched(
      from: start, magnification: 1.5, startCentroid: CGPoint(x: 100, y: 50),
      centroid: CGPoint(x: 100, y: 50), in: frame)
    XCTAssertEqual(zoom.scale, 3)
  }

  func testSnapReturnsNearFitToFitButKeepsRealZoom() {
    let near = PanoPreviewZoom().zoomed(by: 1.03, about: CGPoint(x: 50, y: 50), in: frame)
    XCTAssertTrue(near.isZoomed)
    XCTAssertEqual(near.snapped(), PanoPreviewZoom())
    let real = PanoPreviewZoom().zoomed(by: 1.5, about: CGPoint(x: 50, y: 50), in: frame)
    XCTAssertEqual(real.snapped(), real)
  }

  func testClampedFollowsAShrinkingFrame() {
    let zoom = PanoPreviewZoom().zoomed(by: 2, about: CGPoint(x: 400, y: 200), in: frame)
    XCTAssertEqual(zoom.offset, CGPoint(x: -400, y: -200))
    XCTAssertEqual(
      zoom.clamped(in: CGSize(width: 200, height: 100)).offset, CGPoint(x: -200, y: -100))
  }

  func testDrawnPointsLandOnTheSameCanvasPixelsAtAnyZoom() {
    // Canvas 4000 wide shown 400 points wide: a pixel is 10x the preview's point.
    let toCanvas: (CGPoint) -> CGFloat = { $0.x * 4000 / 400 }
    let target = CGPoint(x: 250, y: 120)  // an unzoomed preview point
    for factor: CGFloat in [1, 2, 5, 8] {
      let zoom = PanoPreviewZoom().zoomed(by: factor, about: target, in: frame)
      let shownAt = CGPoint(
        x: target.x * zoom.scale + zoom.offset.x, y: target.y * zoom.scale + zoom.offset.y)
      XCTAssertEqual(toCanvas(zoom.unzoomed(shownAt)), 2500, accuracy: 1e-6)
    }
  }
}
