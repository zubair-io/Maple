// RevealTargetTests.swift — AssetRef.revealTarget derivation (#2518).

import XCTest
@testable import MapleCore

final class RevealTargetTests: XCTestCase {
    func testLocalAssetRevealsParentFolder() {
        let url = URL(fileURLWithPath: "/photos/2026/IMG_0042.dng")
        let ref = AssetRef(url: url)
        XCTAssertEqual(ref.revealTarget, .local(parent: url.deletingLastPathComponent()))
        XCTAssertEqual(ref.displayFolder, "/photos/2026")
    }

    func testPhotoKitAssetHasNoRevealTarget() {
        // No URL — a PhotoKit-shaped ref.
        let ref = AssetRef(
            displayName: "IMG_0042", hintExtension: "heic",
            stableID: "phasset-local-id", bytesProvider: { Data() })
        XCTAssertEqual(ref.revealTarget, .none)
        XCTAssertNil(ref.displayFolder)
    }
}
