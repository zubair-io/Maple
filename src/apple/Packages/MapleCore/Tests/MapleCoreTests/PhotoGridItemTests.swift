// PhotoGridItemTests.swift — unit tests for the PhotoGridItem model and adapters.
//
// Tests for: default overlays, Identifiable id passthrough, Hashable equality,
// the local asset adapter, and ThumbnailSource routing. Ticket #1490 M0.

import XCTest
@testable import MapleCore

final class PhotoGridItemTests: XCTestCase {

    // MARK: - Default overlays

    func testDefaultOverlaysAreEmpty() {
        let item = PhotoGridItem(id: "x", displayName: "x.dng",
                                 thumbnailSource: .photoKit(localID: "x"))
        XCTAssertEqual(item.overlays.rating, 0)
        XCTAssertNil(item.overlays.flag)
        XCTAssertFalse(item.overlays.isVideo)
        XCTAssertEqual(item.overlays.style, .phone)
    }

    // MARK: - Identifiable

    func testIdPassthrough() {
        let item = PhotoGridItem(id: "abc-123", displayName: "test.dng",
                                 thumbnailSource: .photoKit(localID: "abc-123"))
        XCTAssertEqual(item.id, "abc-123")
    }

    func testDisplayNamePassthrough() {
        let item = PhotoGridItem(id: "x", displayName: "IMG_0001.dng",
                                 thumbnailSource: .photoKit(localID: "x"))
        XCTAssertEqual(item.displayName, "IMG_0001.dng")
    }

    // MARK: - Hashable (id-based)

    func testEqualitySameIDAndOverlaysIgnoresSource() {
        let a = PhotoGridItem(
            id: "same",
            displayName: "a.dng",
            thumbnailSource: .photoKit(localID: "local1"),
            overlays: GridCellOverlays(rating: 2)
        )
        let b = PhotoGridItem(
            id: "same",
            displayName: "b.dng",
            thumbnailSource: .local(AssetRef(url: URL(fileURLWithPath: "/photos/img.dng")), source: nil),
            overlays: GridCellOverlays(rating: 2)
        )
        XCTAssertEqual(a, b, "Same id + same overlays are equal regardless of thumbnail source or displayName")
    }

    func testInequalityWhenOverlaysDiffer() {
        // Critical for SwiftUI: a stable id with changed badges (rating/flag)
        // must compare UNEQUAL so the cell re-renders. (#1490 review — Jules)
        let a = PhotoGridItem(id: "same", displayName: "x.dng",
                              thumbnailSource: .photoKit(localID: "l"))
        let b = PhotoGridItem(
            id: "same",
            displayName: "x.dng",
            thumbnailSource: .photoKit(localID: "l"),
            overlays: GridCellOverlays(rating: 5)
        )
        XCTAssertNotEqual(a, b, "Same id but different overlays must NOT be equal")
        XCTAssertEqual(a.hashValue, b.hashValue, "hash stays id-based — collision is permitted")
    }

    func testHashableInequalityOnDifferentID() {
        let a = PhotoGridItem(id: "aaa", displayName: "a.dng",
                              thumbnailSource: .photoKit(localID: "x"))
        let b = PhotoGridItem(id: "bbb", displayName: "b.dng",
                              thumbnailSource: .photoKit(localID: "x"))
        XCTAssertNotEqual(a, b)
    }

    func testHashableSetMembership() {
        let a = PhotoGridItem(id: "dup", displayName: "a.dng",
                              thumbnailSource: .photoKit(localID: "1"))
        let b = PhotoGridItem(id: "dup", displayName: "b.dng",
                              thumbnailSource: .photoKit(localID: "2"))
        var set = Set<PhotoGridItem>()
        set.insert(a)
        set.insert(b)
        XCTAssertEqual(set.count, 1, "Set must deduplicate items with the same id")
    }

    // MARK: - GridCellOverlays Hashable

    func testOverlaysEquality() {
        let a = GridCellOverlays(rating: 4, flag: .pick, isVideo: false, style: .desktop)
        let b = GridCellOverlays(rating: 4, flag: .pick, isVideo: false, style: .desktop)
        XCTAssertEqual(a, b)
    }

    func testOverlaysInequality() {
        let a = GridCellOverlays(rating: 3)
        let b = GridCellOverlays(rating: 4)
        XCTAssertNotEqual(a, b)
    }

    // MARK: - Local asset adapter

    func testLocalAdapterUsesStableID() {
        let asset = AssetRef(
            displayName: "IMG_0001.dng",
            hintExtension: "dng",
            stableID: "stable-abc",
            bytesProvider: { throw NSError(domain: "test", code: -1) }
        )
        let overlays = GridCellOverlays(rating: 3, flag: .pick, style: .desktop)
        let item = PhotoGridItem(local: asset, source: nil, overlays: overlays)
        XCTAssertEqual(item.id, "stable-abc")
        XCTAssertEqual(item.displayName, "IMG_0001.dng")
        XCTAssertEqual(item.overlays.rating, 3)
        XCTAssertEqual(item.overlays.flag, .pick)
    }

    /// The pano merge sheet (#5486) builds its frames with this adapter and
    /// the browse source; a network-share frame has no file URL, so its
    /// thumbnail can only come from that source.
    func testURLLessAssetRoutesItsThumbnailThroughTheBrowseSource() {
        let frame = AssetRef(
            displayName: "IMG_0001.dng",
            hintExtension: "dng",
            stableID: "smb:/library/pano/IMG_0001.dng",
            bytesProvider: { Data() }
        )
        let source = ThumbnailLoaderSourcelessTests.StubSource(canned: Data())
        let item = PhotoGridItem(local: frame, source: source, overlays: GridCellOverlays())

        XCTAssertNil(frame.primaryURL)
        guard case .thumbnailLoader(let ref, let box) = item.thumbnailSource.resolvedBackend() else {
            return XCTFail("a URL-less local item must load through the thumbnail loader")
        }
        XCTAssertEqual(ref.stableID, frame.stableID)
        XCTAssertTrue(box?.source.map { $0 as AnyObject === source } ?? false,
                      "the loader must receive the browse source")
    }

    func testLocalAdapterFallsBackToUUIDWhenNoStableID() {
        let asset = AssetRef(
            displayName: "noID.dng",
            hintExtension: "dng",
            stableID: nil,
            bytesProvider: { throw NSError(domain: "test", code: -1) }
        )
        let item = PhotoGridItem(local: asset, source: nil, overlays: .init())
        XCTAssertFalse(item.id.isEmpty, "id must not be empty even without a stableID")
        XCTAssertEqual(item.displayName, "noID.dng")
    }

    // MARK: - ThumbnailSource.resolvedBackend (pure routing)

    func testBackendRoutingPhotoKit() {
        let source = ThumbnailSource.photoKit(localID: "pk-id")
        guard case .photoKit(let lid) = source.resolvedBackend() else {
            XCTFail("Expected .photoKit backend"); return
        }
        XCTAssertEqual(lid, "pk-id")
    }

    func testBackendRoutingLocal() {
        let asset = AssetRef.preview()
        let source = ThumbnailSource.local(asset, source: nil)
        guard case .thumbnailLoader(let ref, _) = source.resolvedBackend() else {
            XCTFail("Expected .thumbnailLoader backend"); return
        }
        XCTAssertEqual(ref.id, asset.id)
    }

    func testAHostBadgeIsPartOfATilesEquality() {
        let badge = GridCellBadge(icon: "cloud", accessibilityLabel: "Kept on the server only")
        XCTAssertNil(GridCellOverlays().badge)
        XCTAssertEqual(GridCellOverlays(badge: badge), GridCellOverlays(badge: badge))
        XCTAssertNotEqual(GridCellOverlays(badge: badge), GridCellOverlays())
        XCTAssertNotEqual(
            GridCellOverlays(badge: badge),
            GridCellOverlays(badge: GridCellBadge(icon: "cloud", accessibilityLabel: "Uploading")))
    }

    func testATileIsSpokenWithItsNameItsBadgesAndItsSelection() {
        let badge = GridCellBadge(icon: "cloud", accessibilityLabel: "Kept on the server only")
        func item(_ overlays: GridCellOverlays) -> PhotoGridItem {
            PhotoGridItem(
                id: "a", displayName: "IMG_1", thumbnailSource: .photoKit(localID: "a"),
                overlays: overlays)
        }
        XCTAssertEqual(item(GridCellOverlays()).accessibilityLabel(multiSelectChecked: nil), "IMG_1")
        XCTAssertEqual(
            item(GridCellOverlays(livePhoto: .still)).accessibilityLabel(multiSelectChecked: nil),
            "IMG_1, Live Photo")
        XCTAssertEqual(
            item(GridCellOverlays()).accessibilityLabel(multiSelectChecked: true), "IMG_1, selected")
        XCTAssertEqual(
            item(GridCellOverlays(edited: true)).accessibilityLabel(multiSelectChecked: nil),
            "IMG_1, edited")
        XCTAssertEqual(
            item(GridCellOverlays(livePhoto: .still))
                .accessibilityLabel(multiSelectChecked: false),
            "IMG_1, Live Photo, not selected")
        XCTAssertEqual(
            item(GridCellOverlays(badge: badge)).accessibilityLabel(multiSelectChecked: nil),
            "IMG_1, Kept on the server only")
        XCTAssertEqual(
            item(GridCellOverlays(livePhoto: .still, badge: badge))
                .accessibilityLabel(multiSelectChecked: true),
            "IMG_1, Live Photo, Kept on the server only, selected")
        XCTAssertEqual(
            item(GridCellOverlays(rating: 3, flag: .pick)).accessibilityLabel(multiSelectChecked: nil),
            "IMG_1, picked, 3 stars")
        XCTAssertEqual(
            item(GridCellOverlays(rating: 1, flag: .reject)).accessibilityLabel(multiSelectChecked: nil),
            "IMG_1, rejected, 1 star")
    }
}
