// SourcelessThumbnailRefreshTests.swift — a photo listed without a file URL
// shows the source's thumbnail again once the editor's developed preview has
// gone to the app's sink (#6392).

import CoreImage
import XCTest

@testable import MapleCore
@testable import MapleFormats
@testable import MapleRender

private actor RecordingSink: DisplayPreviewSink {
  private(set) var writes = 0
  func write(_ bytes: Data) async { writes += 1 }
}

/// The first thumbnail asked for is held until released and is the old
/// picture; every later one answers at once with the new picture.
private actor ReplacingSource: ImageSource {
  private(set) var requests = 0
  private var held: CheckedContinuation<Void, Never>?
  nonisolated var thumbnailsWaitOnNetwork: Bool { true }

  func images() async throws -> [ImageRef] { [] }
  func thumb(for ref: ImageRef) async throws -> Data? {
    requests += 1
    guard requests == 1 else { return Data("new".utf8) }
    await withCheckedContinuation { held = $0 }
    return Data("old".utf8)
  }
  func releaseFirst() {
    held?.resume()
    held = nil
  }
  func preview(for ref: ImageRef) async throws -> Data? { nil }
  func rawBytes(for ref: ImageRef) async throws -> Data { throw CancellationError() }
  func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {}
}

@MainActor
final class SourcelessThumbnailRefreshTests: XCTestCase {
  private func remoteAsset(_ id: String) -> AssetRef {
    AssetRef(
      displayName: "\(id).dng", hintExtension: "dng", stableID: id,
      thumbnailProvenance: .remote(origin: "maple-tests.example"),
      bytesProvider: { throw CancellationError() })
  }

  private func uniqueID() -> String { "sourceless-refresh-\(UUID().uuidString)" }

  func testAPreviewTheSinkTookDropsTheCachedThumbnailAndReloadsTheTile() async throws {
    let id = uniqueID()
    let asset = remoteAsset(id)
    let tile = ThumbnailSource.local(asset, source: nil)
    await ThumbnailDiskCache.shared.storeThumbnailData(Data([1, 2, 3]), forKey: id)
    defer { Task { await ThumbnailDiskCache.shared.removeThumbnail(forKey: id) } }
    let keyBefore = DevelopedImageRevision.shared.reloadKey(for: id, source: tile)
    let sink = RecordingSink()
    let session = EditSession(asset: asset, previewSink: sink)

    session.scheduleDisplayPreviewPersist(
      CIImage(color: .red).cropped(to: CGRect(x: 0, y: 0, width: 16, height: 16)))
    await session.persistDisplayPreviewOnExit()

    let writes = await sink.writes
    XCTAssertEqual(writes, 1, "the developed preview went to the app's sink")
    let cached = await ThumbnailDiskCache.shared.thumbnailData(forKey: id)
    XCTAssertNil(cached, "the thumbnail cached before the edit is gone")
    XCTAssertNotEqual(
      DevelopedImageRevision.shared.reloadKey(for: id, source: tile), keyBefore,
      "the tile and the Preview page load again")
    XCTAssertEqual(
      DevelopedImageRevision.shared.decodedKey(for: id, source: tile),
      DevelopedImageRevision.shared.reloadKey(for: id, source: tile))
  }

  func testLeavingWithoutANewPreviewKeepsTheCachedThumbnail() async throws {
    let id = uniqueID()
    let asset = remoteAsset(id)
    let tile = ThumbnailSource.local(asset, source: nil)
    await ThumbnailDiskCache.shared.storeThumbnailData(Data([4, 5, 6]), forKey: id)
    defer { Task { await ThumbnailDiskCache.shared.removeThumbnail(forKey: id) } }
    let keyBefore = DevelopedImageRevision.shared.reloadKey(for: id, source: tile)

    let withSink = EditSession(asset: asset, previewSink: RecordingSink())
    await withSink.persistDisplayPreviewOnExit()
    let withoutSink = EditSession(asset: asset)
    withoutSink.scheduleDisplayPreviewPersist(
      CIImage(color: .red).cropped(to: CGRect(x: 0, y: 0, width: 16, height: 16)))
    await withoutSink.persistDisplayPreviewOnExit()

    let cached = await ThumbnailDiskCache.shared.thumbnailData(forKey: id)
    XCTAssertEqual(cached, Data([4, 5, 6]))
    XCTAssertEqual(DevelopedImageRevision.shared.reloadKey(for: id, source: tile), keyBefore)
  }

  func testAFetchThatBeganBeforeTheReplacementIsNeitherJoinedNorStored() async throws {
    let id = uniqueID()
    let asset = remoteAsset(id)
    let source = ReplacingSource()
    let loader = ThumbnailLoader()
    defer { Task { await ThumbnailDiskCache.shared.removeThumbnail(forKey: id) } }

    let before = Task { await loader.load(for: asset, from: source) }
    let deadline = ContinuousClock.now + .seconds(5)
    while await source.requests == 0, ContinuousClock.now < deadline {
      try? await Task.sleep(for: .milliseconds(5))
    }
    await loader.replaceSourcelessThumbnail(of: asset)

    let after = await loader.load(for: asset, from: source)
    XCTAssertEqual(after, Data("new".utf8), "a load after the replacement asks the source again")
    await source.releaseFirst()
    let old = await before.value
    XCTAssertEqual(old, Data("old".utf8))
    let cached = await ThumbnailDiskCache.shared.thumbnailData(forKey: id)
    XCTAssertEqual(cached, Data("new".utf8), "the older fetch does not store its answer over it")
  }

  func testAReplacedThumbnailLeavesLocalAndPhotoKitKeysAlone() {
    let revisions = DevelopedImageRevision()
    let id = uniqueID()
    let asset = remoteAsset(id)
    let sourceless = ThumbnailSource.local(asset, source: nil)
    let url = URL(fileURLWithPath: "/photos/\(id).dng")
    let local = ThumbnailSource.local(AssetRef(url: url), source: nil)
    XCTAssertEqual(revisions.reloadKey(for: id, source: sourceless), id)

    revisions.didReplaceThumbnail(of: asset)
    revisions.didReplaceThumbnail(of: AssetRef(url: url))

    XCTAssertEqual(revisions.reloadKey(for: id, source: sourceless), "\(id):developed:1")
    XCTAssertEqual(revisions.revision(for: url), 0, "a local file reloads through didPersist")
    XCTAssertEqual(revisions.reloadKey(for: "local", source: local), "local")
    XCTAssertEqual(revisions.reloadKey(for: "ph", source: .photoKit(localID: id)), "ph")
  }
}
