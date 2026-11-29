// An open folder's thumbnail client keeps asking the address it was built
// with. Leaving the home network must cost a bounded number of failed LAN
// requests, not one per thumbnail (#6239).

import XCTest

@testable import MapleCloudKit
@testable import MapleCore

final class CloudServerRouteThumbnailTests: XCTestCase {
  private let identity = URL(string: "https://maple.example.com")!
  private let lan = URL(string: "https://192.168.1.20:3443")!
  private let concurrentFetches = 16

  private struct Run {
    let served: Int
    let failedLANAttempts: Int
    let cleartextRequests: Int
  }

  private let foldersJSON = """
    [{"id":"f1","slug":"photos","path":"/srv/photos","label":"Photos",
      "last_scan":null,"file_count":1000,"created_at":"2026-01-01T00:00:00Z"}]
    """

  private func ok(_ request: URLRequest) -> (Data, HTTPURLResponse) {
    let isFolders = request.url?.path == "/api/folders"
    let response = HTTPURLResponse(
      url: request.url!, statusCode: 200, httpVersion: "HTTP/1.1",
      headerFields: ["Content-Type": isFolders ? "application/json" : "image/avif"])!
    return (Data((isFolders ? foldersJSON : "AVIF").utf8), response)
  }

  /// One thumbnail while the LAN answers, then `count` more after it dies,
  /// `concurrentFetches` at a time, the way a scrolling grid asks.
  private func thumbnailsAfterTheLANDies(
    count: Int, route: CloudServerRoute?, builtOn base: URL
  ) async throws -> Run {
    let lanHost = lan.host
    let lanIsUp = LockedValue(true)
    let failedLAN = LockedValue(0)
    let cleartext = LockedValue(0)
    let deadLAN: (URLRequest) -> Error? = { request in
      if request.url?.scheme == "http" { cleartext.mutate { $0 += 1 } }
      guard request.url?.host == lanHost, !lanIsUp.value else { return nil }
      failedLAN.mutate { $0 += 1 }
      return URLError(.cannotConnectToHost)
    }
    let session = URLSession.stubbedSequence(errorProvider: deadLAN) { [self] in ok($0) }
    let http = AuthenticatedHTTPClient(
      server: identity, urlSession: session,
      tokensProvider: { AuthTokens(access: "stub-access-token", refresh: "stub-refresh-token") },
      onTokensRefreshed: { _ in }, onSignOut: {}, route: route)
    let client = CloudThumbClient(server: base, httpClient: http)

    _ = try await client.thumb(absPath: "/srv/photos/warm.dng")
    lanIsUp.value = false

    let served = await withTaskGroup(of: Bool.self) { group in
      let fetch: @Sendable (Int) async -> Bool = { index in
        (try? await client.thumb(absPath: "/srv/photos/\(index).dng")) != nil
      }
      let first = min(concurrentFetches, count)
      for index in 0..<first { group.addTask { await fetch(index) } }
      var next = first
      var served = 0
      for await didServe in group {
        served += didServe ? 1 : 0
        if next < count {
          let index = next
          group.addTask { await fetch(index) }
          next += 1
        }
      }
      return served
    }
    return Run(
      served: served, failedLANAttempts: failedLAN.value, cleartextRequests: cleartext.value)
  }

  func test_aThousandThumbnailsAfterTheLANDiesFailAtMostOneFetchWindowOnTheLAN() async throws {
    let reports = LockedValue(0)
    let route = CloudServerRoute(identity: identity, lan: lan) { _ in reports.mutate { $0 += 1 } }

    let run = try await thumbnailsAfterTheLANDies(count: 1000, route: route, builtOn: lan)

    XCTAssertEqual(run.served, 1000, "every thumbnail arrives over the public address")
    XCTAssertLessThanOrEqual(run.failedLANAttempts, concurrentFetches)
    XCTAssertGreaterThanOrEqual(run.failedLANAttempts, 1)
    XCTAssertEqual(reports.value, 1, "one re-probe for the outage")
  }

  func test_withoutARouteEveryThumbnailFailsOnTheDeadLAN() async throws {
    let run = try await thumbnailsAfterTheLANDies(count: 1000, route: nil, builtOn: lan)

    XCTAssertEqual(run.served, 0)
    XCTAssertEqual(run.failedLANAttempts, 1000)
  }

  func test_anHTTPSServerIsNeverAskedOverCleartextEvenFromAClientBuiltOnOne() async throws {
    let cleartextLAN = URL(string: "http://192.168.1.20:3000")!
    let route = CloudServerRoute(identity: identity, lan: cleartextLAN)

    let run = try await thumbnailsAfterTheLANDies(count: 50, route: route, builtOn: cleartextLAN)

    XCTAssertEqual(run.served, 50)
    XCTAssertEqual(run.cleartextRequests, 0)
    XCTAssertEqual(run.failedLANAttempts, 0)
  }
}
