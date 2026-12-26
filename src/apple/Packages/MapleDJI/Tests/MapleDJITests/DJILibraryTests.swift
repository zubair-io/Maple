import XCTest

@testable import MapleDJI

final class DJILibraryTests: XCTestCase {
  private func drone(panoramas: [String: Int], ending: String = "DNG") -> DJIPretendDrone {
    let drone = DJIPretendDrone()
    let filed = ISO8601DateFormatter().date(from: "2026-03-09T18:22:33Z")!
    let file = DJIPretendDrone.File(head: DJIPretendDrone.dng(), bytes: 190, date: filed)
    drone.add("DCIM/DJI_001/DJI_20260309142233_0001_D.DNG", file)
    for (name, count) in panoramas {
      for number in 1...count {
        drone.add(
          "DCIM/PANORAMA/\(name)/" + String(format: "PANO_%04d.\(ending)", number), file)
      }
    }
    return drone
  }

  private let photo = DJIPhoto(
    id: 0x4001_0001, listedBytes: 190,
    originalPath: "DCIM/DJI_001/DJI_20260309142233_0001_D.DNG")

  func testPhotosComeFirstThenPanoramasWithProgressToTheEnd() async throws {
    let library = DJILibrary(http: drone(panoramas: ["001_0437": 21, "001_9999": 2]))
    var order: [String] = []
    var last = DJIScanProgress()
    let photo = photo
    for try await event in library.discover(
      storage: 1, photos: { DJIPhotoListing(photos: [photo]) })
    {
      switch event {
      case .photos(let items, let problem):
        XCTAssertTrue(problem.isWhole)
        order += items.map(\.name)
        XCTAssertEqual(
          items.first?.captured, ISO8601DateFormatter().date(from: "2026-03-09T14:22:33Z"))
      case .panorama(let item):
        order.append(item.name)
        XCTAssertEqual(
          item.captured, ISO8601DateFormatter().date(from: "2026-03-09T14:22:33Z"),
          "file dates are moved onto the drone's own clock")
      case .progress(let progress):
        XCTAssertGreaterThanOrEqual(progress.checked, last.checked)
        last = progress
      case .photosUnavailable: XCTFail("the list was read")
      }
    }
    XCTAssertEqual(order, ["DJI_20260309142233_0001_D", "001_0437", "001_9999"])
    XCTAssertEqual(last.checked, 11_000)
    XCTAssertEqual(last.total, 11_000)
    XCTAssertTrue(last.isComplete)
  }

  func testAStoppedSearchPicksUpWhereItLeftOff() async throws {
    let library = DJILibrary(http: drone(panoramas: ["001_0100": 1, "001_5000": 1]))
    var half = DJIScanProgress()
    half.cameras = ["001"]
    half.checked = 1_000 + 4_900
    var found: [String] = []
    for try await event in library.discover(
      storage: 1, from: half, photos: { DJIPhotoListing(photos: []) })
    {
      if case .panorama(let item) = event { found.append(item.name) }
    }
    XCTAssertEqual(found, ["001_5000"])
  }

  func testPanoramasAreStillFoundWhenThePhotoListCannotBeRead() async throws {
    let library = DJILibrary(http: drone(panoramas: ["001_0002": 1]))
    var events: [String] = []
    let problem = DJIListReport(["The drone refused to list its photos."])
    let found = library.discover(
      storage: 1, photos: { DJIPhotoListing(photos: [], report: problem) })
    for try await event in found {
      switch event {
      case .photosUnavailable(let told):
        XCTAssertEqual(told, problem)
        events.append("unavailable")
      case .panorama(let item): events.append(item.name)
      default: break
      }
    }
    XCTAssertEqual(events, ["unavailable", "001_0002"])
  }

  func testAPanoramaBringsThePictureTheDroneMadeOfIt() async throws {
    let taken = try XCTUnwrap(DJIClock.moment("20260309142600"))
    let server = drone(panoramas: ["001_0437": 3, "001_0438": 3])
    let picture = DJIPretendDrone.preview(1)
    for name in ["001_0437", "001_0438"] {
      server.add(
        "DCIM/PANORAMA/\(name)/PANO_0001.DNG",
        .init(head: DJIPretendDrone.dng(taken: taken), bytes: 209, date: .distantPast))
    }
    let path = "DCIM/DJI_001/DJI_20260309142601_0437_D.JPG"
    server.add(path, .init(head: picture, bytes: 63_000_000, date: taken))
    server.add(
      "DCIM/DJI_001/DJI_20260309142604_0438_D.JPG",
      .init(head: picture, bytes: 63_000_000, date: taken))
    let library = DJILibrary(http: server)
    var panoramas: [DJIImportItem] = []
    for try await event in library.discover(storage: 1, photos: { DJIPhotoListing(photos: []) }) {
      if case .panorama(let item) = event { panoramas.append(item) }
    }
    XCTAssertEqual(panoramas.map(\.captured), [taken, taken], "read with no photo to go by")
    let folders = panoramas.compactMap { item -> DJIPanoramaFolder? in
      if case .panorama(let folder) = item.kind { folder } else { nil }
    }
    XCTAssertEqual(folders.map(\.finished?.path), [path, nil], "a photo taken later is not it")
    let sources = try await library.sources(in: folders[0])
    XCTAssertEqual(sources.map(\.isOriginal), [true, true, true, false])
    XCTAssertEqual(sources.last?.format, .jpeg)

    let thumbnails = DJIThumbnails(http: server)
    let missing = try await thumbnails.thumbnail(for: panoramas[0])
    XCTAssertNil(missing)
    server.add(
      "MISC/THM/DJI_001/DJI_20260309142601_0437_D.SCR",
      .init(head: picture, bytes: 9000, date: taken))
    let shown = try await thumbnails.thumbnail(for: panoramas[0])
    XCTAssertEqual(shown, picture)
  }

  func testAnEmptyStorageSaysSo() async {
    let library = DJILibrary(http: DJIPretendDrone())
    do {
      for try await _ in library.discover(storage: 2, photos: { DJIPhotoListing(photos: []) }) {}
      XCTFail("there is no DCIM folder")
    } catch { XCTAssertEqual(error as? DJIFailure, .noStorage) }
  }

  func testSourcesPassAGapAndFallBackToJPEG() async throws {
    let server = drone(panoramas: ["001_0437": 21])
    server.remove("DCIM/PANORAMA/001_0437/PANO_0007.DNG")
    let folder = DJIPanoramaFolder(
      storage: 1, path: "DCIM/PANORAMA/001_0437/", first: nil, fileDate: nil)
    let files = try await DJILibrary(http: server).sources(in: folder)
    XCTAssertEqual(files.count, 20)
    XCTAssertEqual(files.last?.name, "PANO_0021.DNG")

    let stills = DJILibrary(http: drone(panoramas: ["001_0437": 3], ending: "JPG"))
    let jpegs = try await stills.sources(in: folder)
    XCTAssertEqual(jpegs.map(\.format), [.jpeg, .jpeg, .jpeg])
  }

  func testDroneQueryPreservesLiteralSlashesAndRejectsTraversal() throws {
    let url = try DJILibrary.url(path: "DCIM/PANORAMA/001_0123/", storage: 1)
    XCTAssertEqual(
      url.absoluteString, "http://192.168.2.1/v2?storage=1&path=DCIM/PANORAMA/001_0123/")
    for path in [
      "DCIM/../secret", "DCIM//PANORAMA/", "DCIM/file&storage=0", "https://example.com/",
    ] {
      XCTAssertThrowsError(try DJILibrary.url(path: path, storage: 1))
    }
    XCTAssertThrowsError(try DJILibrary.url(path: "DCIM/", storage: 3))
  }

  func testDirectoryRedirectIsExistenceEvidenceWithoutFollowingIt() throws {
    let path = "DCIM/PANORAMA/001_0123/"
    let url = try DJILibrary.url(path: path, storage: 1)
    func response(_ status: Int, _ location: String? = nil) -> HTTPURLResponse {
      HTTPURLResponse(
        url: url, statusCode: status, httpVersion: "HTTP/1.1",
        headerFields: location.map { ["Location": $0] })!
    }
    let valid = response(301, "http://192.168.2.1/v2/?storage=1&path=\(path)")
    XCTAssertEqual(try DJILibrary.classify(valid, path: path, storage: 1)?.path, path)
    XCTAssertNil(try DJILibrary.classify(response(404), path: path, storage: 1))
    for bad in [
      response(403), response(500), response(301),
      response(301, "http://example.com/v2/?storage=1&path=\(path)"),
      response(301, "http://192.168.2.1/v2/?storage=0&path=\(path)"),
    ] {
      XCTAssertThrowsError(try DJILibrary.classify(bad, path: path, storage: 1))
    }
  }

  func testSourceHeadersGiveFullSizeAndDate() throws {
    let path = "DCIM/PANORAMA/001_0123/PANO_0001.DNG"
    func response(_ length: String, _ type: String) throws -> HTTPURLResponse {
      HTTPURLResponse(
        url: try DJILibrary.url(path: path, storage: 1), statusCode: 200, httpVersion: "HTTP/1.1",
        headerFields: [
          "Content-Length": length, "Content-Type": type,
          "Last-Modified": "Sun, 25 Oct 2026 21:28:33 GMT",
        ])!
    }
    let entry = try DJILibrary.classify(
      response("28123136", "application/octet-stream"), path: path, storage: 1)
    XCTAssertEqual(entry?.bytes, 28_123_136)
    XCTAssertEqual(entry?.date, ISO8601DateFormatter().date(from: "2026-10-25T21:28:33Z"))
    XCTAssertThrowsError(
      try DJILibrary.classify(response("341", "text/html"), path: path, storage: 1))
    XCTAssertThrowsError(
      try DJILibrary.classify(response("341", "image/jpeg"), path: path, storage: 1),
      "a JPEG must not pass for a DNG")
  }

  func testThumbnailIsThePreviewInsideTheOriginal() async throws {
    let picture = DJIPretendDrone.preview(3)
    let server = DJIPretendDrone()
    server.add(
      photo.path,
      .init(head: DJIPretendDrone.dng(preview: picture), bytes: 129_000_000, date: .now))
    let thumbnails = DJIThumbnails(http: server)
    let item = DJIImportItem(kind: .photo(photo), captured: nil)
    let found = try await thumbnails.thumbnail(for: item)
    XCTAssertEqual(found, picture)

    server.add(photo.path, .init(head: DJIPretendDrone.dng(), bytes: 190, date: .now))
    let none = try await DJIThumbnails(http: server).thumbnail(for: item)
    XCTAssertNil(none, "an original with no preview gives no picture")
  }
}
