#if os(macOS)
  import MapleCanvasUI
  import MapleCore
  import MapleUI
  import SwiftUI
  import XCTest

  @testable import MapleLibraryUI

  /// The marks a folder screen's tile carries: an amber dot once edited, and
  /// the check while selecting.
  @MainActor
  final class TileMarksTests: XCTestCase {
    private let side = 200
    private let dot = CGPoint(x: 186, y: 186)
    private let check = CGPoint(x: 13, y: 24)
    private let frame = CGPoint(x: 1, y: 100)

    func testOnlyAnEditedPhotoCarriesTheDot() throws {
      let plain = try tile(edited: false, checked: nil)
      let edited = try tile(edited: true, checked: nil)
      XCTAssertNotEqual(colour(plain, dot), colour(edited, dot))
      XCTAssertEqual(colour(plain, check), colour(edited, check))
    }

    func testAPhotoBeingSelectedIsMarkedTopLeftAndFramedOnceChecked() throws {
      let resting = try tile(edited: false, checked: nil)
      let unchecked = try tile(edited: false, checked: false)
      let checked = try tile(edited: false, checked: true)
      XCTAssertNotEqual(colour(resting, check), colour(unchecked, check))
      XCTAssertNotEqual(colour(unchecked, check), colour(checked, check))
      XCTAssertEqual(colour(resting, frame), colour(unchecked, frame))
      XCTAssertNotEqual(colour(unchecked, frame), colour(checked, frame))
    }

    private func tile(edited: Bool, checked: Bool?) throws -> NSBitmapImageRep {
      let item = PhotoGridItem(
        id: "a", displayName: "a.dng", thumbnailSource: .photoKit(localID: "a"),
        overlays: GridCellOverlays(style: .desktop, edited: edited))
      let cell = PhotoThumbnailCell(
        item: item, provider: .local(), displayMode: .fill, multiSelectChecked: checked
      )
      .frame(width: CGFloat(side), height: CGFloat(side))
      let image = try XCTUnwrap(ImageRenderer(content: cell).cgImage)
      XCTAssertEqual(image.width, side)
      return NSBitmapImageRep(cgImage: image)
    }

    private func colour(_ image: NSBitmapImageRep, _ point: CGPoint) -> NSColor? {
      image.colorAt(x: Int(point.x), y: Int(point.y))
    }
  }
#endif
