// A photo the second app keeps on its server has no file URL. Once the
// editor's developed preview has gone to the app, leaving the editor drops
// the thumbnail Maple cached and the grid asks the server again (#6392).

import CoreImage
import MapleConsumerCheck
import MapleLibrary
import MapleRender
import XCTest

@MainActor
final class SecondAppThumbnailRefreshTests: XCTestCase {
  func testLeavingTheEditorAsksTheServerForThePhotosNewThumbnail() async throws {
    let id = String(Int.random(in: 1_000_000...9_999_999))
    let source = SecondAppRemoteSource(account: "second.test/ada", photos: [id: Data([1])])
    source.serverRenderedThumbnail(of: id, stamp: "listed")
    let browse = BrowseViewModel()
    await browse.loadSource(source)
    let asset = try XCTUnwrap(browse.assets.first)
    defer { Task { await ThumbnailDiskCache.shared.removeThumbnail(forKey: id) } }
    let tile = ThumbnailSource.local(asset, source: ImageSourceBox(source))
    let before = await ThumbnailLoader.shared.load(for: asset, from: source)
    let keyBefore = DevelopedImageRevision.shared.reloadKey(for: id, source: tile)

    let uploads = SecondAppPreviewUploads()
    let session = EditSession(asset: asset, previewSink: uploads)
    let frame = CIImage(color: CIColor(red: 0.4, green: 0.6, blue: 0.2))
      .cropped(to: CGRect(x: 0, y: 0, width: 64, height: 48))
    session.scheduleDisplayPreviewPersist(frame)
    await session.persistDisplayPreviewOnExit()

    let uploaded = await uploads.uploads
    XCTAssertEqual(uploaded.count, 1)
    XCTAssertNotEqual(
      DevelopedImageRevision.shared.reloadKey(for: id, source: tile), keyBefore,
      "the tile and the Preview page load the photo again")
    let after = await ThumbnailLoader.shared.load(for: asset, from: source)
    let requests = await source.thumbnailRequests
    XCTAssertEqual(requests, 2, "the server is asked again although its listing stamp is the same")
    XCTAssertNotEqual(after, before)
  }
}
