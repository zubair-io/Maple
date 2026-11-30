import CoreImage
import XCTest

@testable import MapleCore
@testable import MapleFormats

final class RenderedPreviewCacheWriteTests: XCTestCase {
  func testInvalidationClearsMemoryWithoutConfiguredDiskCache() async {
    let cache = RenderedPreviewCache()
    let original = FileManager.default.temporaryDirectory
      .appendingPathComponent("unconfigured-\(UUID().uuidString).dng")
    await cache.storePreview(image(), for: original, screenWidth: 64)
    let before = await cache.preview(for: original, screenWidth: 64)
    XCTAssertNotNil(before)
    await cache.invalidate(assetURL: original)
    let after = await cache.preview(for: original, screenWidth: 64)
    XCTAssertNil(after, "Memory invalidation must not depend on optional disk storage (#3978)")
  }

  func testQueuedWriteCannotAcquireNewerSidecarRevision() async throws {
    let (cache, original, root) = try await makeCache()
    let captured = await cache.captureWrite(for: original, screenWidth: 64)
    let snapshot = try XCTUnwrap(captured)
    let sidecar = SidecarPath.sidecarURL(for: original)
    var model = AdjustmentModel.default
    model.exposure = 2
    try XMPSerializer.serialize(model: model, culling: CullingState())
      .write(to: sidecar, atomically: true, encoding: .utf8)
    try FileManager.default.setAttributes(
      [.modificationDate: Date(timeIntervalSince1970: 1_800_000_000)], ofItemAtPath: sidecar.path)
    await cache.storePreview(image(), for: snapshot)
    let wrongRevision = await cache.preview(for: original, screenWidth: 64)
    XCTAssertNil(wrongRevision)
    XCTAssertEqual(
      try FileManager.default.contentsOfDirectory(
        atPath: root.appendingPathComponent(".maple/previews").path
      ).count, 0)
  }

  func testQueuedWriteKeepsOriginalFolderAndLateCaptureRejectsDifferentFolder() async throws {
    let (cache, original, root) = try await makeCache()
    let captured = await cache.captureWrite(for: original, screenWidth: 64)
    let snapshot = try XCTUnwrap(captured)
    let other = root.appendingPathComponent("other")
    await cache.configure(folderURL: other)
    let lateCapture = await cache.captureWrite(for: original, screenWidth: 64)
    XCTAssertNil(lateCapture, "An old session must not capture the new folder's destination")
    await cache.storePreview(image(), for: snapshot)
    let originalFiles = try FileManager.default.contentsOfDirectory(
      atPath: root.appendingPathComponent(".maple/previews").path)
    let otherFiles = try FileManager.default.contentsOfDirectory(
      atPath: other.appendingPathComponent(".maple/previews").path)
    XCTAssertEqual(originalFiles.count, 1)
    XCTAssertTrue(otherFiles.isEmpty)
    let reopened = RenderedPreviewCache()
    await reopened.configure(folderURL: root)
    let persisted = await reopened.preview(for: original, screenWidth: 64)
    XCTAssertNotNil(persisted)
  }

  /// #5033: the Timeline opens a saved folder's file while another folder is
  /// configured; its preview must not land in that unrelated folder.
  func testPreviewOfAFileFromAnotherFolderIsNotWrittenIntoTheOpenFolder() async throws {
    let (cache, _, root) = try await makeCache()
    let elsewhere = root.appendingPathComponent("elsewhere")
    try FileManager.default.createDirectory(at: elsewhere, withIntermediateDirectories: true)
    let foreign = elsewhere.appendingPathComponent("foreign.png")
    try SidecarContractIO.makeSyntheticOriginal(at: foreign)

    await cache.storePreview(image(), for: foreign, screenWidth: 64)

    let inMemory = await cache.preview(for: foreign, screenWidth: 64)
    XCTAssertNotNil(inMemory, "the preview stays usable in memory")
    XCTAssertEqual(
      try FileManager.default.contentsOfDirectory(
        atPath: root.appendingPathComponent(".maple/previews").path
      ).count, 0)
  }

  func testNewWriteRemovesTheFileItSupersedesAtAnyWidthAndNothingElse() async throws {
    let (cache, original, root) = try await makeCache()
    let previews = root.appendingPathComponent(".maple/previews")
    let sidecar = SidecarPath.sidecarURL(for: original)
    let bystander = previews.appendingPathComponent("not-ours.jpg")
    try Data([1]).write(to: bystander)
    await cache.storePreview(image(), for: original, screenWidth: 64)
    let first = try jpgNames(in: previews).subtracting(["not-ours.jpg"])
    XCTAssertEqual(first.count, 1)

    await cache.storePreview(image(), for: original, screenWidth: 128)
    let afterResize = try jpgNames(in: previews).subtracting(["not-ours.jpg"])
    XCTAssertEqual(afterResize.count, 1, "a new width supersedes the old one")
    XCTAssertNotEqual(afterResize, first)
    let otherWidthInSession = await cache.preview(for: original, screenWidth: 64)
    XCTAssertNotNil(otherWidthInSession, "memory keeps the other width for this session")

    try touch(sidecar, to: 1_800_000_000)
    await cache.storePreview(image(), for: original, screenWidth: 128)
    let afterEdit = try jpgNames(in: previews).subtracting(["not-ours.jpg"])
    XCTAssertEqual(afterEdit.count, 1)
    XCTAssertNotEqual(afterEdit, afterResize)
    let staleOtherWidth = await cache.preview(for: original, screenWidth: 64)
    XCTAssertNil(staleOtherWidth, "an edit makes the other width's memory copy unreachable")
    XCTAssertTrue(try jpgNames(in: previews).contains("not-ours.jpg"))
    XCTAssertTrue(FileManager.default.fileExists(atPath: original.path))
    XCTAssertTrue(FileManager.default.fileExists(atPath: sidecar.path))
    let current = await cache.preview(for: original, screenWidth: 128)
    XCTAssertNotNil(current)
  }

  func testAnotherPhotoAtTheSameSlotSurvivesAWrite() async throws {
    let (cache, original, root) = try await makeCache()
    let previews = root.appendingPathComponent(".maple/previews")
    let second = root.appendingPathComponent("second.png")
    try SidecarContractIO.makeSyntheticOriginal(at: second)
    await cache.storePreview(image(), for: second, screenWidth: 64)
    let secondFiles = try jpgNames(in: previews)
    XCTAssertEqual(secondFiles.count, 1)

    await cache.storePreview(image(), for: original, screenWidth: 64)
    let slots = Set(try jpgNames(in: previews).map { $0.split(separator: "_")[1] })
    XCTAssertEqual(slots.count, 1, "both photos' files carry the same slot")
    try touch(SidecarPath.sidecarURL(for: original), to: 1_800_000_000)
    await cache.storePreview(image(), for: original, screenWidth: 128)

    let names = try jpgNames(in: previews)
    XCTAssertTrue(secondFiles.isSubset(of: names), "the other photo's preview must survive")
    XCTAssertEqual(names.count, 2)
    let stillServed = await cache.preview(for: second, screenWidth: 64)
    XCTAssertNotNil(stillServed)
  }

  func testNamedSidecarBranchKeepsItsOwnFile() async throws {
    let (cache, original, root) = try await makeCache()
    let previews = root.appendingPathComponent(".maple/previews")
    let branch = root.appendingPathComponent("original-alt.xmp")
    try XMPSerializer.serialize(model: .default, culling: CullingState())
      .write(to: branch, atomically: true, encoding: .utf8)
    await cache.storePreview(image(), for: original, screenWidth: 64)
    let primaryFile = try jpgNames(in: previews)
    XCTAssertEqual(primaryFile.count, 1)
    await cache.storePreview(image(), for: original, screenWidth: 64, sidecarURL: branch)
    let firstBranchFile = try jpgNames(in: previews).subtracting(primaryFile)
    XCTAssertEqual(firstBranchFile.count, 1)

    try touch(branch, to: 1_800_000_000)
    await cache.storePreview(image(), for: original, screenWidth: 64, sidecarURL: branch)

    let names = try jpgNames(in: previews)
    XCTAssertTrue(primaryFile.isSubset(of: names), "the primary file stays")
    XCTAssertTrue(firstBranchFile.isDisjoint(with: names), "the old branch file is replaced")
    XCTAssertEqual(names.count, 2)
  }

  func testFirstWriteInANewSessionSweepsOlderRunFilesOfThePhotoOnly() async throws {
    let (cache, original, root) = try await makeCache()
    let previews = root.appendingPathComponent(".maple/previews")
    await cache.storePreview(image(), for: original, screenWidth: 64)
    let earlierRun = try jpgNames(in: previews)
    let urlHash = String(try XCTUnwrap(earlierRun.first).prefix(16))
    let legacy = "\(urlHash)_" + String(repeating: "a", count: 32) + ".jpg"
    let otherPhoto =
      String(repeating: "b", count: 16) + "_" + String(repeating: "a", count: 32) + ".jpg"
    for name in [legacy, otherPhoto] {
      try Data([1]).write(to: previews.appendingPathComponent(name))
    }
    try touch(SidecarPath.sidecarURL(for: original), to: 1_800_000_000)

    let nextRun = RenderedPreviewCache()
    await nextRun.configure(folderURL: root)
    await nextRun.storePreview(image(), for: original, screenWidth: 128)

    let names = try jpgNames(in: previews)
    XCTAssertTrue(earlierRun.isDisjoint(with: names))
    XCTAssertFalse(names.contains(legacy))
    XCTAssertTrue(names.contains(otherPhoto))
    XCTAssertEqual(names.count, 2)
  }

  func testSupersededFileStaysReadableByAnOpenReader() async throws {
    let (cache, original, root) = try await makeCache()
    let previews = root.appendingPathComponent(".maple/previews")
    await cache.storePreview(image(), for: original, screenWidth: 64)
    let old = previews.appendingPathComponent(try XCTUnwrap(try jpgNames(in: previews).first))
    let reader = try FileHandle(forReadingFrom: old)
    defer { try? reader.close() }
    try touch(SidecarPath.sidecarURL(for: original), to: 1_800_000_000)
    await cache.storePreview(image(), for: original, screenWidth: 64)
    XCTAssertFalse(FileManager.default.fileExists(atPath: old.path))
    XCTAssertGreaterThan(try XCTUnwrap(try reader.readToEnd()).count, 0)
  }

  private func jpgNames(in dir: URL) throws -> Set<String> {
    Set(
      try FileManager.default.contentsOfDirectory(atPath: dir.path).filter { $0.hasSuffix(".jpg") })
  }

  private func touch(_ url: URL, to epoch: TimeInterval) throws {
    try FileManager.default.setAttributes(
      [.modificationDate: Date(timeIntervalSince1970: epoch)], ofItemAtPath: url.path)
  }

  private func makeCache() async throws -> (RenderedPreviewCache, URL, URL) {
    let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
    addTeardownBlock { try? FileManager.default.removeItem(at: root) }
    let original = root.appendingPathComponent("original.png")
    try SidecarContractIO.makeSyntheticOriginal(at: original)
    try XMPSerializer.serialize(model: .default, culling: CullingState())
      .write(to: SidecarPath.sidecarURL(for: original), atomically: true, encoding: .utf8)
    let cache = RenderedPreviewCache()
    await cache.configure(folderURL: root)
    return (cache, original, root)
  }

  private func image() -> CIImage {
    CIImage(color: .green).cropped(to: CGRect(x: 0, y: 0, width: 64, height: 32))
  }
}
