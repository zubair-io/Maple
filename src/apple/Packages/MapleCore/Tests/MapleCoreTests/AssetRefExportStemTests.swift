import XCTest

@testable import MapleCore

final class AssetRefExportStemTests: XCTestCase {
  private func stem(_ displayName: String) -> String {
    AssetRef(displayName: displayName, hintExtension: nil) { Data() }.exportStem
  }

  func testSourceExtensionIsDropped() {
    XCTAssertEqual(stem("harbour.jpg"), "harbour")
    XCTAssertEqual(stem("DSC_0100.DNG"), "DSC_0100")
    XCTAssertEqual(stem("clip.mov"), "clip")
  }

  func testDotsThatAreNotAMediaExtensionAreKept() {
    XCTAssertEqual(stem("IMG_1.v2"), "IMG_1.v2")
    XCTAssertEqual(stem("2026.12.24.nef"), "2026.12.24")
    XCTAssertEqual(stem("ED7AC36B-A150/L0/001"), "ED7AC36B-A150/L0/001")
  }

  func testLocalFileLosesOnlyItsOwnExtension() {
    let asset = AssetRef(url: URL(fileURLWithPath: "/photos/harbour.jpg.dng"))
    XCTAssertEqual(asset.exportStem, "harbour.jpg")
  }
}
