// RevealInFileManagerSelectionTests.swift — AssetRef.isRevealEligible and
// RevealInFileManagerSelection.urls(for:in:) (#2658).

import XCTest
@testable import MapleCore

final class RevealInFileManagerSelectionTests: XCTestCase {
    private func localAsset(_ path: String) -> AssetRef {
        AssetRef(url: URL(fileURLWithPath: path))
    }

    private func shareAsset(_ name: String) -> AssetRef {
        AssetRef(
            displayName: name, hintExtension: "dng",
            stableID: "smb:/lib/\(name)",
            bytesProvider: { Data() })
    }

    private func photoKitAsset(_ name: String) -> AssetRef {
        AssetRef(
            displayName: name, hintExtension: "heic",
            stableID: "phasset-\(name)",
            bytesProvider: { Data() })
    }

    // MARK: - isRevealEligible

    func testLocalAssetIsEligible() {
        XCTAssertTrue(localAsset("/photos/2026/a.dng").isRevealEligible)
    }

    func testShareAssetIsNotEligible() {
        XCTAssertFalse(shareAsset("a.dng").isRevealEligible)
    }

    func testPhotoKitAssetIsNotEligible() {
        XCTAssertFalse(photoKitAsset("a").isRevealEligible)
    }

    // MARK: - urls(for:in:)

    func testMixedSelection_OnlyEligibleURLsReturned_InGridOrder() {
        let local1 = localAsset("/photos/2026/a.dng")
        let share = shareAsset("b.dng")
        let local2 = localAsset("/photos/2026/c.dng")
        let assets = [local1, share, local2]
        let ids = Set([local1.id, share.id, local2.id])

        let urls = RevealInFileManagerSelection.urls(for: ids, in: assets)

        XCTAssertEqual(urls, [local1.primaryURL!, local2.primaryURL!])
    }

    func testAllIneligibleSelection_ReturnsEmpty() {
        let share = shareAsset("a.dng")
        let photoKit = photoKitAsset("b")
        let assets = [share, photoKit]
        let ids = Set([share.id, photoKit.id])

        XCTAssertTrue(RevealInFileManagerSelection.urls(for: ids, in: assets).isEmpty)
    }

    func testEmptySelection_ReturnsEmpty() {
        let assets = [localAsset("/photos/2026/a.dng")]

        XCTAssertTrue(RevealInFileManagerSelection.urls(for: [], in: assets).isEmpty)
    }

    func testSingleEligibleAssetInLargerSelection() {
        let local = localAsset("/photos/2026/a.dng")
        let share = shareAsset("b.dng")
        let assets = [local, share]
        let ids = Set([local.id, share.id])

        XCTAssertEqual(RevealInFileManagerSelection.urls(for: ids, in: assets), [local.primaryURL!])
    }
}
