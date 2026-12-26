import XCTest

@testable import MapleDJI

final class DJIPanoramaLibraryTests: XCTestCase {
  func testDroneQueryPreservesLiteralSlashesAndRejectsTraversal() throws {
    let url = try DJIPanoramaHTTP.url(path: "DCIM/PANORAMA/001_0123/", storage: 1)
    XCTAssertEqual(
      url.absoluteString, "http://192.168.2.1/v2?storage=1&path=DCIM/PANORAMA/001_0123/")
    for path in [
      "DCIM/../secret", "DCIM//PANORAMA/", "DCIM/file&storage=0", "https://example.com/",
    ] {
      XCTAssertThrowsError(try DJIPanoramaHTTP.url(path: path, storage: 1))
    }
    XCTAssertThrowsError(try DJIPanoramaHTTP.url(path: "DCIM/", storage: 3))
  }

  func testDirectoryRedirectIsExistenceEvidenceWithoutFollowingAutoindex() throws {
    let path = "DCIM/PANORAMA/001_0123/"
    let url = try DJIPanoramaHTTP.url(path: path, storage: 1)
    func response(_ status: Int, _ location: String? = nil) -> HTTPURLResponse {
      HTTPURLResponse(
        url: url, statusCode: status, httpVersion: "HTTP/1.1",
        headerFields: location.map { ["Location": $0] })!
    }
    let valid = response(301, "http://192.168.2.1/v2/?storage=1&path=\(path)")
    let entry = try DJIPanoramaHTTP.classify(valid, path: path, storage: 1)
    XCTAssertEqual(entry?.path, path)
    XCTAssertNil(entry?.bytes)
    XCTAssertNil(try DJIPanoramaHTTP.classify(response(404), path: path, storage: 1))
    for bad in [
      response(403), response(500), response(301),
      response(301, "http://example.com/v2/?storage=1&path=\(path)"),
      response(301, "http://192.168.2.1/v2/?storage=0&path=\(path)"),
    ] {
      XCTAssertThrowsError(try DJIPanoramaHTTP.classify(bad, path: path, storage: 1))
    }
  }

  func testSourceHeadersProvideFullSizeAndDateWithoutDownloadingPixels() throws {
    let path = "DCIM/PANORAMA/001_0123/PANO_0001.DNG"
    let url = try DJIPanoramaHTTP.url(path: path, storage: 1)
    let response = HTTPURLResponse(
      url: url, statusCode: 200, httpVersion: "HTTP/1.1",
      headerFields: [
        "Content-Length": "28123136", "Content-Type": "application/octet-stream",
        "Last-Modified": "Sun, 25 Oct 2026 21:28:33 GMT",
      ])!
    let entry = try DJIPanoramaHTTP.classify(response, path: path, storage: 1)
    XCTAssertEqual(entry?.bytes, 28_123_136)
    XCTAssertEqual(entry?.date, ISO8601DateFormatter().date(from: "2026-10-25T21:28:33Z"))
    let bad = HTTPURLResponse(
      url: url, statusCode: 200, httpVersion: "HTTP/1.1",
      headerFields: [
        "Content-Length": "341", "Content-Type": "text/html",
      ])!
    XCTAssertThrowsError(try DJIPanoramaHTTP.classify(bad, path: path, storage: 1))
  }

  func testBatchRejectsInvalidDestinationBeforeCreatingOrDownloading() async throws {
    let folder = DJIPanoramaFolder(storage: 1, path: "DCIM/PANORAMA/001_0123/", fileDate: nil)
    for name in ["", "..", "a/b", "a\\b", "line\nname"] {
      do {
        _ = try await DJIPanoramaBatch().download(items: [.panorama(folder)], name: name) { _ in }
        XCTFail("Unsafe import destination must not be accepted")
      } catch { XCTAssertTrue(error is ProbeFailure) }
    }
  }

  func testJpegOnlyPanoramaCanSupplyDateButCannotMasqueradeAsDNG() throws {
    let path = "DCIM/PANORAMA/001_0123/PANO_0001.JPG"
    let response = HTTPURLResponse(
      url: try DJIPanoramaHTTP.url(path: path, storage: 1), statusCode: 200,
      httpVersion: "HTTP/1.1",
      headerFields: [
        "Content-Length": "20549632", "Content-Type": "image/jpeg",
        "Last-Modified": "Mon, 06 Apr 2026 06:52:13 GMT",
      ])!
    let entry = try DJIPanoramaHTTP.classify(response, path: path, storage: 1)
    XCTAssertEqual(entry?.bytes, 20_549_632)
    XCTAssertNotNil(entry?.date)
    XCTAssertThrowsError(
      try DJIPanoramaHTTP.classify(
        response, path: "DCIM/PANORAMA/001_0123/PANO_0001.DNG", storage: 1))
  }
}
