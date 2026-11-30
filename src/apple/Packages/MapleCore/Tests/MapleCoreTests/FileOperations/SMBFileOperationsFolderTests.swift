// SMBFileOperationsFolderTests.swift — folder CRUD + trash for the SMB
// engine (issue #2631), against the in-memory `FakeSMBTransport`.

import XCTest
@testable import MapleCore
@testable import MapleSourceSMB

final class SMBFileOperationsFolderTests: XCTestCase {

    func testCreateFolderFailsOnCollision() async throws {
        let t = FakeSMBTransport()
        _ = try await SMBFileOperations.createFolder(named: "Album", in: "/", transport: t)

        do {
            _ = try await SMBFileOperations.createFolder(named: "Album", in: "/", transport: t)
            XCTFail("expected destinationExists")
        } catch FileOperationError.destinationExists {
            // expected
        }
    }

    func testRenameFolderMovesItsContentsAlong() async throws {
        let t = FakeSMBTransport()
        await t.seed("pixels", at: "/Old/IMG_1.dng")

        let renamed = try await SMBFileOperations.renameFolder("/Old", to: "New", transport: t)

        XCTAssertEqual(renamed, "/New")
        let oldGone = await !t.fileExists(at: "/Old/IMG_1.dng")
        XCTAssertTrue(oldGone)
        let movedContents = await t.fileContents(at: "/New/IMG_1.dng")
        XCTAssertEqual(movedContents, "pixels")
    }

    func testMoveFolderRefusesToMoveIntoItsOwnSubtree() async throws {
        let t = FakeSMBTransport()
        do {
            _ = try await SMBFileOperations.moveFolder("/Album", into: "/Album/Sub", transport: t)
            XCTFail("expected invalidDestination")
        } catch FileOperationError.invalidDestination {
            // expected
        }
    }

    func testDeleteFolderMovesTheWholeSubtreeIntoMapleTrash() async throws {
        let t = FakeSMBTransport()
        await t.seed("a", at: "/2024/Paris/IMG_1.dng")
        await t.seed("b", at: "/2024/Paris/IMG_2.dng")

        let trashed = try await SMBFileOperations.deleteFolder("/2024", transport: t)

        XCTAssertEqual(trashed, "/.maple/trash/2024")
        let oldGone = await !t.fileExists(at: "/2024/Paris/IMG_1.dng")
        XCTAssertTrue(oldGone)
        let a = await t.fileContents(at: "/.maple/trash/2024/Paris/IMG_1.dng")
        let b = await t.fileContents(at: "/.maple/trash/2024/Paris/IMG_2.dng")
        XCTAssertEqual(a, "a")
        XCTAssertEqual(b, "b")
    }

    // MARK: - Folder trash writes a marker per contained photo (#2945)

    func testDeleteFolderWritesAMarkerForEveryContainedPhoto() async throws {
        let t = FakeSMBTransport()
        await t.seed("a", at: "/2024/Paris/IMG_1.dng")
        await t.seed("b", at: "/2024/Paris/IMG_2.dng")

        _ = try await SMBFileOperations.deleteFolder("/2024", transport: t)

        let items = await SMBFileOperations.listMapleTrash(transport: t)
        XCTAssertEqual(items.count, 2)
        XCTAssertTrue(items.allSatisfy { $0.trashedDate != nil })
    }

    /// Restoring a folder-trashed photo is per-`TrashedItem` (there is no
    /// folder-level restore) and hides it from the trash the same way a
    /// single-file copy-only restore does (#4139).
    func testRestoringAFolderTrashedPhotoHidesItFromTheTrash() async throws {
        let t = FakeSMBTransport()
        await t.seed("a", at: "/2024/Paris/IMG_1.dng")
        _ = try await SMBFileOperations.deleteFolder("/2024", transport: t)

        let restored = try await SMBFileOperations.restoreFromMapleTrash(
            "/.maple/trash/2024/Paris/IMG_1.dng", transport: t)

        XCTAssertEqual(restored.primaryPath, "/2024/Paris/IMG_1.dng")
        let items = await SMBFileOperations.listMapleTrash(transport: t)
        XCTAssertEqual(items.count, 0)
    }

    /// The whole point of #2945: a folder-trashed photo must be reachable
    /// by the SAME 30-day sweep a single-file trash already is — before
    /// this fix `deleteFolder` wrote no marker at all, so
    /// `sweepExpiredMapleTrash` silently skipped it forever.
    func testSweepExpiredMapleTrashPurgesFolderTrashedPhotosPastTheRetentionWindow() async throws {
        let t = FakeSMBTransport()
        await t.seed("a", at: "/2024/Paris/IMG_1.dng")
        await t.seed("b", at: "/2024/Paris/IMG_2.dng")
        _ = try await SMBFileOperations.deleteFolder("/2024", transport: t)

        for path in ["/.maple/trash/2024/Paris/IMG_1.dng", "/.maple/trash/2024/Paris/IMG_2.dng"] {
            await SMBFileOperations.removeTrashedMarker(forItemAt: path, transport: t)
            await SMBFileOperations.writeTrashedMarker(
                forItemAt: path, date: Date().addingTimeInterval(-40 * 86_400), transport: t)
        }

        let purged = await SMBFileOperations.sweepExpiredMapleTrash(olderThanDays: 30, transport: t)

        XCTAssertEqual(purged, 2)
        let remaining = await SMBFileOperations.listMapleTrash(transport: t)
        XCTAssertEqual(remaining.count, 0)
    }

    func testTrashAssetIntoMapleTrashPreservesRelativeStructure() async throws {
        let t = FakeSMBTransport()
        await t.seed("pixels", at: "/2024/Paris/IMG_1.dng")

        let outcome = try await SMBFileOperations.trash("/2024/Paris/IMG_1.dng", transport: t)

        XCTAssertEqual(outcome.primaryPath, "/.maple/trash/2024/Paris/IMG_1.dng")
        let oldGone = await !t.fileExists(at: "/2024/Paris/IMG_1.dng")
        XCTAssertTrue(oldGone)
    }

    // MARK: - Restore / list / purge (#2653)

    func testListMapleTrashFindsTheTrashedItem() async throws {
        let t = FakeSMBTransport()
        await t.seed("pixels", at: "/2024/Paris/IMG_1.dng")
        _ = try await SMBFileOperations.trash("/2024/Paris/IMG_1.dng", transport: t)

        let items = await SMBFileOperations.listMapleTrash(transport: t)

        XCTAssertEqual(items.count, 1)
        XCTAssertEqual(items[0].originalRelativePath, "2024/Paris/IMG_1.dng")
        XCTAssertNotNil(items[0].trashedDate)
    }

    func testRestoreFromMapleTrashPutsTheItemBackAtItsOriginalLocation() async throws {
        let t = FakeSMBTransport()
        await t.seed("pixels", at: "/2024/Paris/IMG_1.dng")
        let trashed = try await SMBFileOperations.trash("/2024/Paris/IMG_1.dng", transport: t)

        let restored = try await SMBFileOperations.restoreFromMapleTrash(trashed.primaryPath, transport: t)

        XCTAssertEqual(restored.primaryPath, "/2024/Paris/IMG_1.dng")
        let backOnDisk = await t.fileExists(at: "/2024/Paris/IMG_1.dng")
        XCTAssertTrue(backOnDisk)
        let items = await SMBFileOperations.listMapleTrash(transport: t)
        XCTAssertEqual(items.count, 0)
    }

    func testPermanentlyDeleteFromMapleTrashRemovesThePrimary() async throws {
        let t = FakeSMBTransport()
        await t.seed("pixels", at: "/IMG_1.dng")
        _ = try await SMBFileOperations.trash("/IMG_1.dng", transport: t)
        let item = await SMBFileOperations.listMapleTrash(transport: t)[0]

        try await SMBFileOperations.permanentlyDeleteFromMapleTrash(item, transport: t)

        let gone = await !t.fileExists(at: item.primaryPath)
        XCTAssertTrue(gone)
        let items = await SMBFileOperations.listMapleTrash(transport: t)
        XCTAssertEqual(items.count, 0)
    }

    func testSweepExpiredMapleTrashPurgesOnlyItemsOlderThanTheThreshold() async throws {
        let t = FakeSMBTransport()
        await t.seed("old", at: "/OLD.dng")
        let oldOutcome = try await SMBFileOperations.trash("/OLD.dng", transport: t)
        await t.seed("recent", at: "/RECENT.dng")
        _ = try await SMBFileOperations.trash("/RECENT.dng", transport: t)

        // Back-date the OLD item's marker.
        await SMBFileOperations.removeTrashedMarker(forItemAt: oldOutcome.primaryPath, transport: t)
        await SMBFileOperations.writeTrashedMarker(
            forItemAt: oldOutcome.primaryPath, date: Date().addingTimeInterval(-40 * 86_400), transport: t)

        let purged = await SMBFileOperations.sweepExpiredMapleTrash(olderThanDays: 30, transport: t)

        XCTAssertEqual(purged, 1)
        let remaining = await SMBFileOperations.listMapleTrash(transport: t)
        XCTAssertEqual(remaining.count, 1)
        XCTAssertEqual(remaining[0].originalRelativePath, "RECENT.dng")
    }

    /// Review finding — same irreversible-primitive guard as the local
    /// engine's `testPermanentlyDeleteFromMapleTrashRefusesAPathOutsideMapleTrash`.
    func testPermanentlyDeleteFromMapleTrashRefusesAPathOutsideMapleTrash() async throws {
        let t = FakeSMBTransport()
        await t.seed("still here", at: "/LIVE.dng")
        let bogusItem = TrashedItem(
            id: "/LIVE.dng", primaryPath: "/LIVE.dng", sidecarPath: nil,
            originalRelativePath: "LIVE.dng", trashedDate: Date(), size: 10)

        do {
            try await SMBFileOperations.permanentlyDeleteFromMapleTrash(bogusItem, transport: t)
            XCTFail("expected invalidDestination")
        } catch FileOperationError.invalidDestination {
            // expected
        }
        let stillThere = await t.fileExists(at: "/LIVE.dng")
        XCTAssertTrue(stillThere, "the live file must be untouched")
    }

    func testSweepOrphanedMarkersRemovesAMarkerWhosePrimaryIsGone() async throws {
        let t = FakeSMBTransport()
        await t.seed("pixels", at: "/IMG_1.dng")
        let outcome = try await SMBFileOperations.trash("/IMG_1.dng", transport: t)
        // Simulate the primary vanishing externally, leaving its marker behind.
        try await t.removeItem(atPath: outcome.primaryPath)

        let removed = await SMBFileOperations.sweepOrphanedMarkers(transport: t)

        XCTAssertEqual(removed, 1)
        let items = await SMBFileOperations.listMapleTrash(transport: t)
        XCTAssertEqual(items.count, 0)
    }

    // MARK: - Name validation (#2645 review — same traversal guard as the
    // local engine's `LocalFileOperationsFolderTests`, against the fake
    // transport since there's no SMB server in this environment).

    func testCreateFolderRefusesATraversalName() async throws {
        let t = FakeSMBTransport()
        do {
            _ = try await SMBFileOperations.createFolder(named: "../x", in: "/", transport: t)
            XCTFail("expected invalidName")
        } catch FileOperationError.invalidName {
            // expected
        }
        let escaped = await t.fileExists(at: "/../x")
        XCTAssertFalse(escaped)
    }

    func testCreateFolderRefusesAnEmbeddedSeparator() async throws {
        let t = FakeSMBTransport()
        do {
            _ = try await SMBFileOperations.createFolder(named: "a/b", in: "/", transport: t)
            XCTFail("expected invalidName")
        } catch FileOperationError.invalidName {
            // expected
        }
    }

    func testCreateFolderRefusesDotAndDotDot() async throws {
        let t = FakeSMBTransport()
        for name in [".", ".."] {
            do {
                _ = try await SMBFileOperations.createFolder(named: name, in: "/", transport: t)
                XCTFail("expected invalidName for \(name)")
            } catch FileOperationError.invalidName {
                // expected
            }
        }
    }

    func testRenameFolderRefusesATraversalName() async throws {
        let t = FakeSMBTransport()
        await t.seed("pixels", at: "/Album/IMG_1.dng")
        do {
            _ = try await SMBFileOperations.renameFolder("/Album", to: "../escaped", transport: t)
            XCTFail("expected invalidName")
        } catch FileOperationError.invalidName {
            // expected
        }
        let stillThere = await t.fileExists(at: "/Album/IMG_1.dng")
        XCTAssertTrue(stillThere, "a rejected rename must not touch the folder")
    }
}
