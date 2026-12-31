// LibraryGridZoomTests.swift — unit tests for the pure pinch-to-resize
// geometry in `MapleLibraryUI/LibraryGridZoom.swift`. App-target sibling of
// PreviewViewVMTests (same `@testable import Maple` arrangement).

import Foundation
import XCTest

@testable import Maple
@testable import MapleLibraryUI

final class LibraryGridZoomTests: XCTestCase {

  /// iPhone 17 Pro grid width: 402pt screen minus the 2pt padding each side.
  private let width: CGFloat = 398

  // MARK: - One tier's layout

  func testCellSizeAccountsForGutters() {
    XCTAssertEqual(LibraryGridZoom.cellSize(columns: 1, width: width), 398)
    XCTAssertEqual(LibraryGridZoom.cellSize(columns: 3, width: width), (398 - 4) / 3, accuracy: 1e-9)
    XCTAssertEqual(LibraryGridZoom.cellSize(columns: 5, width: width), (398 - 8) / 5, accuracy: 1e-9)
  }

  func testCellRectWalksRowsAndColumns() {
    let size = LibraryGridZoom.cellSize(columns: 3, width: width)
    let r4 = LibraryGridZoom.cellRect(index: 4, columns: 3, width: width)
    XCTAssertEqual(r4.minX, size + 2, accuracy: 1e-9)
    XCTAssertEqual(r4.minY, size + 2, accuracy: 1e-9)
    XCTAssertEqual(r4.width, size, accuracy: 1e-9)
    XCTAssertEqual(r4.height, size, accuracy: 1e-9)
    let r2 = LibraryGridZoom.cellRect(index: 2, columns: 3, width: width)
    XCTAssertEqual(r2.maxX, width, accuracy: 1e-9)
  }

  func testGridHeightMatchesRowsAndGutters() {
    let size = LibraryGridZoom.cellSize(columns: 3, width: width)
    XCTAssertEqual(LibraryGridZoom.gridHeight(count: 0, columns: 3, width: width), 0)
    XCTAssertEqual(LibraryGridZoom.gridHeight(count: 1, columns: 3, width: width), size, accuracy: 1e-9)
    XCTAssertEqual(LibraryGridZoom.gridHeight(count: 7, columns: 3, width: width), 3 * size + 4, accuracy: 1e-9)
  }

  func testFocalCellFindsTheCellUnderAPoint() {
    let size = LibraryGridZoom.cellSize(columns: 3, width: width)
    let hit = LibraryGridZoom.focalCell(
      at: CGPoint(x: size + 2 + size / 4, y: size + 2 + size / 2), columns: 3, width: width, count: 24)
    XCTAssertEqual(hit?.index, 4)
    XCTAssertEqual(hit!.fraction.x, 0.25, accuracy: 1e-6)
    XCTAssertEqual(hit!.fraction.y, 0.5, accuracy: 1e-6)
  }

  func testFocalCellClampsGuttersEdgesAndTheTail() {
    // Past the right edge / below the last row → last cell, fraction clamped.
    let far = LibraryGridZoom.focalCell(at: CGPoint(x: 10_000, y: 10_000), columns: 3, width: width, count: 7)
    XCTAssertEqual(far?.index, 6)
    XCTAssertEqual(far!.fraction.x, 1)
    // A negative point → first cell.
    let before = LibraryGridZoom.focalCell(at: CGPoint(x: -5, y: -5), columns: 3, width: width, count: 7)
    XCTAssertEqual(before?.index, 0)
    XCTAssertEqual(before!.fraction.x, 0)
    // The last row of an incomplete grid: column 2 of row 2 does not exist → clamp to the tail.
    let size = LibraryGridZoom.cellSize(columns: 3, width: width)
    let tail = LibraryGridZoom.focalCell(
      at: CGPoint(x: 2 * (size + 2) + 1, y: 2 * (size + 2) + 1), columns: 3, width: width, count: 7)
    XCTAssertEqual(tail?.index, 6)
    XCTAssertNil(LibraryGridZoom.focalCell(at: .zero, columns: 3, width: width, count: 0))
  }

  func testPointOfCellRoundTripsFocalCell() {
    let p = LibraryGridZoom.point(ofCell: 11, fraction: CGPoint(x: 0.3, y: 0.7), columns: 5, width: width)
    let back = LibraryGridZoom.focalCell(at: p, columns: 5, width: width, count: 24)
    XCTAssertEqual(back?.index, 11)
    XCTAssertEqual(back!.fraction.x, 0.3, accuracy: 1e-6)
    XCTAssertEqual(back!.fraction.y, 0.7, accuracy: 1e-6)
  }

  func testIndicesIntersectingAWindow() {
    let size = LibraryGridZoom.cellSize(columns: 3, width: width)
    // Rows 1 and 2 (partially) → cells 3..<9.
    let range = LibraryGridZoom.indices(
      intersecting: (size + 10)...(2 * (size + 2) + 5), columns: 3, width: width, count: 24)
    XCTAssertEqual(range, 3..<9)
    // A window past the end clamps to the last row.
    XCTAssertEqual(LibraryGridZoom.indices(intersecting: 5_000...6_000, columns: 3, width: width, count: 7), 6..<7)
    XCTAssertTrue(LibraryGridZoom.indices(intersecting: 0...10, columns: 3, width: width, count: 0).isEmpty)
  }

  // MARK: - Where a pinch is between the tiers

  func testNoMovementIsTheBaseTierAtProgressZero() {
    let i = LibraryGridZoom.interpolation(baseColumns: 3, magnification: 1, width: width)
    XCTAssertEqual(i.from, 3)
    XCTAssertEqual(i.progress, 0, accuracy: 1e-9)
    XCTAssertEqual(i.overscale, 1)
    XCTAssertEqual(i.settledColumns, 3)
  }

  func testPinchOutWalksTowardFewerColumns() {
    let three = LibraryGridZoom.cellSize(columns: 3, width: width)
    let two = LibraryGridZoom.cellSize(columns: 2, width: width)
    // Halfway between the 3-up and 2-up cell sizes.
    let m = ((three + two) / 2) / three
    let i = LibraryGridZoom.interpolation(baseColumns: 3, magnification: m, width: width)
    XCTAssertEqual(i.from, 3)
    XCTAssertEqual(i.to, 2)
    XCTAssertEqual(i.progress, 0.5, accuracy: 1e-6)
    XCTAssertEqual(i.settledColumns, 2)
    // Well past 2-up, on the way to 1-up: the pair shifts.
    let one = LibraryGridZoom.cellSize(columns: 1, width: width)
    let m2 = (two + (one - two) * 0.25) / three
    let j = LibraryGridZoom.interpolation(baseColumns: 3, magnification: m2, width: width)
    XCTAssertEqual(j.from, 2)
    XCTAssertEqual(j.to, 1)
    XCTAssertEqual(j.progress, 0.25, accuracy: 1e-6)
    XCTAssertEqual(j.settledColumns, 2)
  }

  func testPinchInWalksTowardMoreColumns() {
    let three = LibraryGridZoom.cellSize(columns: 3, width: width)
    let four = LibraryGridZoom.cellSize(columns: 4, width: width)
    let m = (three - (three - four) * 0.8) / three
    let i = LibraryGridZoom.interpolation(baseColumns: 3, magnification: m, width: width)
    XCTAssertEqual(i.from, 3)
    XCTAssertEqual(i.to, 4)
    XCTAssertEqual(i.progress, 0.8, accuracy: 1e-6)
    XCTAssertEqual(i.settledColumns, 4)
  }

  func testPastTheEndTiersRubberBands() {
    // Pinching out past full width from 1-up: same tier, damped overscale.
    let i = LibraryGridZoom.interpolation(baseColumns: 1, magnification: 2, width: width)
    XCTAssertEqual(i.from, 1)
    XCTAssertEqual(i.to, 1)
    XCTAssertEqual(i.progress, 0)
    XCTAssertGreaterThan(i.overscale, 1)
    XCTAssertLessThan(i.overscale, 1 + LibraryGridZoom.rubberBandCap)
    XCTAssertEqual(i.settledColumns, 1)
    // Pinching in past the densest tier: same tier, damped shrink below 1,
    // never past the cap however far the fingers go.
    let j = LibraryGridZoom.interpolation(baseColumns: 7, magnification: 0.5, width: width)
    XCTAssertEqual(j.from, 7)
    XCTAssertEqual(j.to, 7)
    XCTAssertLessThan(j.overscale, 1)
    XCTAssertGreaterThan(j.overscale, 1 / (1 + LibraryGridZoom.rubberBandCap))
    XCTAssertEqual(j.settledColumns, 7)
    let far = LibraryGridZoom.interpolation(baseColumns: 7, magnification: 0.001, width: width)
    XCTAssertEqual(far.overscale, 1 / (1 + LibraryGridZoom.rubberBandCap), accuracy: 1e-6)
    // The band itself: identity at rest, monotonic, capped.
    XCTAssertEqual(LibraryGridZoom.rubberBand(1), 1)
    XCTAssertLessThan(LibraryGridZoom.rubberBand(1.5), LibraryGridZoom.rubberBand(2))
    XCTAssertLessThan(LibraryGridZoom.rubberBand(2), LibraryGridZoom.rubberBand(4))
    XCTAssertEqual(LibraryGridZoom.rubberBand(1_000_000), 1 + LibraryGridZoom.rubberBandCap, accuracy: 1e-6)
    // A persisted count that is not a tier interpolates as the identity.
    let odd = LibraryGridZoom.interpolation(baseColumns: 6, magnification: 1.7, width: width)
    XCTAssertEqual(odd.from, 6)
    XCTAssertEqual(odd.to, 6)
    XCTAssertEqual(odd.progress, 0)
    XCTAssertEqual(odd.overscale, 1)
    // Exactly at the widest tier from 3-up is 1-up, progress 1, no overscale.
    let one = LibraryGridZoom.cellSize(columns: 1, width: width)
    let three = LibraryGridZoom.cellSize(columns: 3, width: width)
    let k = LibraryGridZoom.interpolation(baseColumns: 3, magnification: one / three, width: width)
    XCTAssertEqual(k.settledColumns, 1)
    XCTAssertEqual(k.overscale, 1, accuracy: 1e-6)
  }

  func testInterpolatedRectIsContinuousAcrossATierPair() {
    let start = LibraryGridZoom.interpolatedRect(index: 7, from: 3, to: 5, progress: 0, width: width)
    XCTAssertEqual(start, LibraryGridZoom.cellRect(index: 7, columns: 3, width: width))
    let end = LibraryGridZoom.interpolatedRect(index: 7, from: 3, to: 5, progress: 1, width: width)
    XCTAssertEqual(end, LibraryGridZoom.cellRect(index: 7, columns: 5, width: width))
    let mid = LibraryGridZoom.interpolatedRect(index: 7, from: 3, to: 5, progress: 0.5, width: width)
    XCTAssertEqual(mid.width, (start.width + end.width) / 2, accuracy: 1e-9)
    XCTAssertEqual(mid.minY, (start.minY + end.minY) / 2, accuracy: 1e-9)
  }

  /// The pinched photo has one frame in both tiers, every other photo sits
  /// straight in its own tier's rows, and each end is that tier's own grid.
  func testAPinchDrawsStraightRowsOfBothTiersAroundThePinchedPhoto() {
    let g = LibraryGridZoom.Geometry(width: 665, count: 60)
    let focal = 9
    func drawn(_ index: Int, _ tier: Int, _ i: LibraryGridZoom.Interpolation) -> CGRect {
      let layer = g.layer(columns: tier, focalIndex: focal, at: i)
      let own = g.cellRect(index: index, columns: tier)
      return CGRect(
        x: layer.offset.x + layer.scale * own.minX, y: layer.offset.y + layer.scale * own.minY,
        width: layer.scale * own.width, height: layer.scale * own.height)
    }
    for progress in [0, 0.25, 0.5, 0.933, 1] as [CGFloat] {
      let i = LibraryGridZoom.Interpolation(from: 3, to: 2, progress: progress, overscale: 1)
      let pinched = g.interpolatedRect(index: focal, from: 3, to: 2, progress: progress)
      for tier in i.tiers {
        let here = drawn(focal, tier, i)
        XCTAssertEqual(here.minX, pinched.minX, accuracy: 1e-6)
        XCTAssertEqual(here.minY, pinched.minY, accuracy: 1e-6)
        XCTAssertEqual(here.width, pinched.width, accuracy: 1e-6)
        for row in 0..<4 {
          let first = drawn(row * tier, tier, i)
          let last = drawn(row * tier + tier - 1, tier, i)
          XCTAssertEqual(first.minY, last.minY, accuracy: 1e-6, "a row is level")
          XCTAssertEqual(first.minX, drawn(0, tier, i).minX, accuracy: 1e-6, "rows line up")
        }
      }
      XCTAssertEqual(i.tiers.map(i.opacity(ofTier:)).max(), 1, "one tier is always solid")
    }
    let start = LibraryGridZoom.Interpolation(from: 3, to: 2, progress: 0, overscale: 1)
    let end = LibraryGridZoom.Interpolation(from: 3, to: 2, progress: 1, overscale: 1)
    let whole = LibraryGridZoom.TierLayer(scale: 1, offset: .zero, opacity: 1)
    XCTAssertEqual(g.layer(columns: 3, focalIndex: focal, at: start), whole)
    XCTAssertEqual(start.opacity(ofTier: 2), 0)
    XCTAssertEqual(g.layer(columns: 2, focalIndex: focal, at: end), whole)
    XCTAssertEqual(end.opacity(ofTier: 3), 0)
    let past = LibraryGridZoom.Interpolation(from: 1, to: 1, progress: 0, overscale: 1.05)
    XCTAssertEqual(past.tiers, [1])
    XCTAssertEqual(past.opacity(ofTier: 1), 1)
  }

  func testOverlaySliceStaysBoundedHoweverDeepThePinch() {
    // 5000 photos; the pinch is on photo 4000, far down the grid. Every
    // tier's window is centred on that photo, so it is a few screens of cells.
    let reach: CGFloat = 2 * 874
    let g = LibraryGridZoom.Geometry(width: width, count: 5000)
    for tier in LibraryGridZoom.columnTiers {
      let slice = g.overlaySlice(
        columns: tier, focalIndex: 4000, focalFraction: CGPoint(x: 0.5, y: 0.5), reach: reach)
      XCTAssertTrue(slice.contains(4000))
      let rows = (reach / (LibraryGridZoom.cellSize(columns: tier, width: width) + 2)).rounded(.up)
      XCTAssertLessThanOrEqual(slice.count, tier * (2 * Int(rows) + 1), "tier \(tier)")
    }
    let empty = LibraryGridZoom.Geometry(width: width, count: 0)
    XCTAssertTrue(
      empty.overlaySlice(columns: 3, focalIndex: 0, focalFraction: .zero, reach: reach).isEmpty)
  }

  func testHeightDeltaIsTheTargetTiersExtraRoom() {
    let toSparser = LibraryGridZoom.heightDelta(count: 30, from: 5, to: 3, width: width)
    XCTAssertEqual(
      toSparser,
      LibraryGridZoom.gridHeight(count: 30, columns: 3, width: width)
        - LibraryGridZoom.gridHeight(count: 30, columns: 5, width: width), accuracy: 1e-9)
    XCTAssertGreaterThan(toSparser, 0)
    XCTAssertLessThan(LibraryGridZoom.heightDelta(count: 30, from: 3, to: 5, width: width), 0)
    XCTAssertEqual(LibraryGridZoom.heightDelta(count: 30, from: 3, to: 3, width: width), 0)
  }

  // MARK: - Full-width tier with whole photos

  func testTiersAreDenseAndSquare() {
    XCTAssertEqual(LibraryGridZoom.columnTiers, [1, 2, 3, 4, 5, 7])
    let g = LibraryGridZoom.Geometry(width: width, count: 24)
    for columns in LibraryGridZoom.columnTiers {
      let r = g.cellRect(index: 7, columns: columns)
      XCTAssertEqual(r.width, r.height, accuracy: 1e-9, "tier \(columns) must be square")
      XCTAssertEqual(r, LibraryGridZoom.cellRect(index: 7, columns: columns, width: width))
      XCTAssertEqual(g.gridHeight(columns: columns), LibraryGridZoom.gridHeight(count: 24, columns: columns, width: width), accuracy: 1e-9)
      let p = CGPoint(x: 100, y: 500)
      XCTAssertEqual(g.focalCell(at: p, columns: columns)?.index, LibraryGridZoom.focalCell(at: p, columns: columns, width: width, count: 24)?.index)
      XCTAssertEqual(g.indices(intersecting: 300...900, columns: columns), LibraryGridZoom.indices(intersecting: 300...900, columns: columns, width: width, count: 24))
    }
    XCTAssertNil(LibraryGridZoom.Geometry(width: width, count: 0).focalCell(at: .zero, columns: 1))
  }

  func testNearestTierAndStoredValidation() {
    XCTAssertEqual(LibraryGridZoom.nearestColumns(cellWidth: 398, width: width), 1)
    XCTAssertEqual(LibraryGridZoom.nearestColumns(cellWidth: 130, width: width), 3)
    XCTAssertEqual(LibraryGridZoom.nearestColumns(cellWidth: 78, width: width), 5)
    XCTAssertEqual(LibraryGridZoom.nearestColumns(cellWidth: 56, width: width), 7)
    XCTAssertEqual(LibraryGridZoom.validatedColumns(5), 5)
    XCTAssertEqual(LibraryGridZoom.validatedColumns(4), 4)
    XCTAssertEqual(LibraryGridZoom.validatedColumns(6), 3)
    XCTAssertEqual(LibraryGridZoom.validatedColumns(-1), 3)
    XCTAssertEqual(LibraryGridZoom.validatedColumns(13), 7, "as many as this grid has")
  }

  func testTheRustGridsLevelIsKeptAsColumns() {
    for columns in [1, 3, 5, 9, 13] {
      let zoom = LibraryGridZoom.rustZoom(columns: columns)
      XCTAssertEqual(LibraryGridZoom.columns(rustZoom: zoom), columns)
    }
    XCTAssertEqual(LibraryGridZoom.rustZoom(columns: 1), 0, "whole photos")
    XCTAssertLessThan(LibraryGridZoom.rustZoom(columns: 3), 0, "the grid's own columns")
  }
}
