import CoreImage
import Observation
import XCTest

@testable import MapleCore

@MainActor
final class DevelopedImageRevisionTests: XCTestCase {
  func testEditedBytesBypassTheStableIdDecodeCache() async throws {
    let revisions = DevelopedImageRevision()
    let url = URL(fileURLWithPath: "/photos/test_0002.dng")
    let id = UUID().uuidString
    let oldBytes = try encodedImage(size: 8)
    let editedBytes = try encodedImage(size: 16)
    let originalKey = revisions.decodedKey(for: id, url: url)
    let original = await ThumbnailDecoder.image(for: oldBytes, key: originalKey)
    let stale = await ThumbnailDecoder.image(for: editedBytes, key: originalKey)
    XCTAssertTrue(original === stale, "Stable asset IDs alone retain pre-edit pixels")

    revisions.didPersist(for: url)
    let edited = await ThumbnailDecoder.image(
      for: editedBytes, key: revisions.decodedKey(for: id, url: url))
    XCTAssertEqual(edited?.width, 16)
    XCTAssertEqual(original?.width, 8)
    XCTAssertFalse(original === edited)
  }

  func testSourceAwareKeysRetainLocalRevisionsAndPhotoKitIdentity() {
    let revisions = DevelopedImageRevision()
    let url = URL(fileURLWithPath: "/photos/shared.dng")
    let asset = AssetRef(url: url)
    let source = ThumbnailSource.local(asset, source: nil)
    XCTAssertEqual(revisions.decodedKey(for: "local", source: source), "local")
    revisions.didPersist(for: url)
    XCTAssertEqual(
      revisions.decodedKey(for: "local", source: source),
      revisions.decodedKey(for: "local", url: url))
    XCTAssertEqual(revisions.decodedKey(for: "ph:local", source: .photoKit(localID: "ph:local")), "ph:local")
  }

  func testExternalSidecarRemovalChangesDecodedBitmapIdentity() throws {
    let folder = FileManager.default.temporaryDirectory
      .appendingPathComponent("maple-revision-sidecar-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: folder) }
    let asset = folder.appendingPathComponent("photo.jpg")
    let sidecar = SidecarPath.sidecarURL(for: asset)
    try Data([0x01]).write(to: asset)
    try Data("<xmp>crop</xmp>".utf8).write(to: sidecar)

    let revisions = DevelopedImageRevision()
    let withEdit = revisions.decodedKey(for: "photo", url: asset)
    try FileManager.default.removeItem(at: sidecar)
    let withoutEdit = revisions.decodedKey(for: "photo", url: asset)
    XCTAssertNotEqual(withEdit, withoutEdit)

    try Data("<xmp>crop</xmp>".utf8).write(to: sidecar)
    XCTAssertNotEqual(withoutEdit, revisions.decodedKey(for: "photo", url: asset))
  }

  func testAsyncSourceKeyChangesWithoutMainThreadTaskKeyIO() async throws {
    let folder = FileManager.default.temporaryDirectory
      .appendingPathComponent("maple-async-revision-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: folder) }
    let assetURL = folder.appendingPathComponent("photo.jpg")
    try Data([0x01]).write(to: assetURL)
    let source = ThumbnailSource.local(AssetRef(url: assetURL), source: nil)
    let revisions = DevelopedImageRevision()
    let taskKey = revisions.reloadKey(for: "photo", source: source)
    let before = await revisions.decodedKeyAsync(for: "photo", source: source)
    XCTAssertEqual(before, revisions.decodedKey(for: "photo", source: source))

    let sidecar = SidecarPath.sidecarURL(for: assetURL)
    try Data("<xmp>crop</xmp>".utf8).write(to: sidecar)
    XCTAssertEqual(taskKey, revisions.reloadKey(for: "photo", source: source))
    let after = await revisions.decodedKeyAsync(for: "photo", source: source)
    XCTAssertNotEqual(before, after)
    XCTAssertEqual(after, revisions.decodedKey(for: "photo", source: source))
  }

  func testSaveChangesOnlyTheEditedFilesLoadIdentity() {
    let revisions = DevelopedImageRevision()
    let first = URL(fileURLWithPath: "/first/IMG.dng")
    let second = URL(fileURLWithPath: "/second/IMG.dng")
    let changed = expectation(description: "Retained SwiftUI image observes save")
    withObservationTracking {
      _ = revisions.revision(for: first)
    } onChange: {
      changed.fulfill()
    }
    revisions.didPersist(for: first)
    XCTAssertEqual(revisions.revision(for: first), 1)
    XCTAssertEqual(revisions.revision(for: second), 0)
    XCTAssertEqual(revisions.decodedKey(for: "unsaved", url: nil), "unsaved")
    wait(for: [changed], timeout: 1)
  }

  private func encodedImage(size: Int, color: CIColor = .red) throws -> Data {
    let image = CIImage(color: color).cropped(
      to: CGRect(x: 0, y: 0, width: size, height: size))
    return try XCTUnwrap(ThumbnailEncoder.encode(image, ctx: CIContext()))
  }
}
