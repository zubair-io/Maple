#if os(iOS)
  import MapleCore
  import XCTest

  @testable import Maple
  @testable import MapleLibraryUI

  final class PhoneAssetMovePickerTests: XCTestCase {
    func testLocalSelectionMustStayInsideAuthorizedRoot() {
      let source = PhoneAssetMoveSource.local(
        rootURL: URL(fileURLWithPath: "/Library/Photos"), rootBookmark: Data([1]))
      let inside = AssetRef(url: URL(fileURLWithPath: "/Library/Photos/Trip/a.dng"))
      let sibling = AssetRef(url: URL(fileURLWithPath: "/Library/Photos-Other/b.dng"))

      XCTAssertTrue(PhoneAssetMoveEligibility.canMove([inside], from: source))
      XCTAssertFalse(PhoneAssetMoveEligibility.canMove([inside, sibling], from: source))
      XCTAssertNil(source.destination(at: "/Library/Photos-Other"))
      XCTAssertNotNil(source.destination(at: "/Library/Photos/Trip"))
    }

    func testNoEmptyOrUnauthenticatedLocalMove() {
      let source = PhoneAssetMoveSource.local(
        rootURL: URL(fileURLWithPath: "/Photos"), rootBookmark: Data())
      XCTAssertFalse(PhoneAssetMoveEligibility.canMove([], from: source))
      XCTAssertFalse(
        PhoneAssetMoveEligibility.canMove(
          [AssetRef(url: URL(fileURLWithPath: "/Photos/a.dng"))], from: source))
    }

    func testDirectChildRequiresOneVisibleLevel() {
      XCTAssertTrue(PhoneAssetMoveEligibility.isDirectChild("/Photos/Trip", of: "/Photos"))
      XCTAssertFalse(PhoneAssetMoveEligibility.isDirectChild("/Photos/Trip/Day", of: "/Photos"))
      XCTAssertFalse(PhoneAssetMoveEligibility.isDirectChild("/Photos/.maple", of: "/Photos"))
      XCTAssertTrue(PhoneAssetMoveEligibility.isWithin("/Photos/Trip", root: "/"))
      XCTAssertFalse(PhoneAssetMoveEligibility.isWithin("../Photos/Trip", root: "/Photos"))
    }

    func testPhotoKitAssetCannotMoveIntoAFolder() {
      let source = PhoneAssetMoveSource.local(
        rootURL: URL(fileURLWithPath: "/Photos"), rootBookmark: Data([1]))
      let photoKitAsset = AssetRef(
        displayName: "image.dng", hintExtension: "dng", stableID: "ph-id",
        thumbnailProvenance: .photoKit, bytesProvider: { Data() })

      XCTAssertFalse(PhoneAssetMoveEligibility.canMove([photoKitAsset], from: source))
      XCTAssertNil(source.destination(at: "/Elsewhere/Trip"))
    }
  }
#endif
