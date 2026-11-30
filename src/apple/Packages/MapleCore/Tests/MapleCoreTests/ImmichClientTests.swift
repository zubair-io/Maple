import XCTest

@testable import MapleCore

final class ImmichClientTests: XCTestCase {
  func testNormalizedBaseURLAcceptsWhatPeoplePaste() throws {
    let cases = [
      "photos.example.com": "https://photos.example.com",
      "https://photos.example.com/": "https://photos.example.com",
      "https://photos.example.com/api": "https://photos.example.com",
      "  http://192.168.1.20:2283/api/ ": "http://192.168.1.20:2283",
      "https://example.com/immich/api?x=1#y": "https://example.com/immich",
    ]
    for (input, expected) in cases {
      XCTAssertEqual(try ImmichClient.normalizedBaseURL(input).absoluteString, expected, input)
    }
    XCTAssertThrowsError(try ImmichClient.normalizedBaseURL("ftp://photos.example.com"))
    XCTAssertThrowsError(try ImmichClient.normalizedBaseURL(""))
  }

  func testValidateSendsTheKeyAndAcceptsAnAllKey() async throws {
    let server = FakeImmichServer()
    let key = try await server.client().validate()
    XCTAssertEqual(key.permissions, ["all"])
    XCTAssertNil(server.requests("GET", "server/version").first?.apiKey)
    XCTAssertEqual(server.requests("GET", "api-keys/me").first?.apiKey, "secret")
  }

  func testValidateNamesTheMissingPermissions() async {
    let server = FakeImmichServer()
    server.update { $0.permissions = ["asset.read", "asset.view", "album.read"] }
    await XCTAssertThrowsImmich(
      try await server.client().validate(),
      .missingPermissions(["asset.download", "asset.update"]))
  }

  func testValidateRefusesAServerOlderThanV3() async {
    let server = FakeImmichServer()
    server.update { $0.version = (2, 5, 6) }
    await XCTAssertThrowsImmich(
      try await server.client().validate(),
      .unsupportedVersion(ImmichServerVersion(major: 2, minor: 5, patch: 6)))
  }

  func testWrongKeyIsUnauthorized() async {
    let server = FakeImmichServer()
    await XCTAssertThrowsImmich(
      try await server.client(apiKey: "wrong").albums(), .unauthorized)
  }

  func testPhotosAsksForTimelineImagesOfOneAlbum() async throws {
    let server = FakeImmichServer()
    server.update {
      $0.assets["a"] = .init(id: "a", rating: 4, albums: ["trip"])
      $0.assets["b"] = .init(id: "b")
    }
    let page = try await server.client().photos(albumID: "trip", page: 1)
    XCTAssertEqual(page.items.map(\.id), ["a"])
    XCTAssertEqual(page.items.first?.exifInfo?.rating, 4)
    let body = try XCTUnwrap(server.requests("POST", "search/metadata").first?.body)
    let sent = try XCTUnwrap(JSONSerialization.jsonObject(with: body) as? [String: Any])
    XCTAssertEqual(sent["albumIds"] as? [String], ["trip"])
    XCTAssertEqual(sent["type"] as? String, "IMAGE")
    XCTAssertEqual(sent["visibility"] as? String, "timeline")
    XCTAssertEqual(sent["withExif"] as? Bool, true)
  }

  func testClearingTheRatingSendsAnExplicitNull() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a", rating: 3) }
    try await server.client().setRating(assetID: "a", rating: nil)
    let body = try XCTUnwrap(server.requests("PUT", "assets/a").first?.body)
    XCTAssertEqual(String(decoding: body, as: UTF8.self), #"{"rating":null}"#)
    XCTAssertNil(server.read { $0.assets["a"]?.rating })
  }

  func testMetadataKeepsOnlyStringFieldsOfOtherAppsEntries() throws {
    let json = #"""
      [{"key":"other.app","value":{"n":1,"label":"x"},"updatedAt":"2026-05-01T10:00:00.000Z"}]
      """#
    let entries = try JSONDecoder().decode([ImmichMetadataEntry].self, from: Data(json.utf8))
    XCTAssertEqual(entries.first?.value, ["label": "x"])
    XCTAssertNotNil(entries.first?.updatedDate)
  }

  func testDownloadOriginalWritesTheBytes() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a", original: Data("RAW!".utf8)) }
    let destination = FileManager.default.temporaryDirectory
      .appendingPathComponent(UUID().uuidString).appendingPathComponent("a.dng")
    defer { try? FileManager.default.removeItem(at: destination.deletingLastPathComponent()) }
    try await server.client().downloadOriginal(id: "a", to: destination)
    XCTAssertEqual(try Data(contentsOf: destination), Data("RAW!".utf8))
  }
}

func XCTAssertThrowsImmich<T>(
  _ expression: @autoclosure () async throws -> T, _ expected: ImmichError,
  file: StaticString = #filePath, line: UInt = #line
) async {
  do {
    _ = try await expression()
    XCTFail("expected \(expected)", file: file, line: line)
  } catch let error as ImmichError {
    XCTAssertEqual(error, expected, file: file, line: line)
  } catch {
    XCTFail("expected \(expected), got \(error)", file: file, line: line)
  }
}
