import XCTest

@testable import MapleCloudKit

final class CloudServerRouteTests: XCTestCase {
  private let identity = URL(string: "https://maple.example.com")!
  private let lan = URL(string: "https://192.168.1.20:3443")!

  private func route(reports: LockedValue<[URL]> = LockedValue([])) -> CloudServerRoute {
    CloudServerRoute(identity: identity, lan: lan) { lan in reports.mutate { $0.append(lan) } }
  }

  private func send(
    _ route: CloudServerRoute, _ request: URLRequest, recording attempts: LockedValue<[URLRequest]>,
    failing failure: @escaping (URL) -> Error?
  ) async throws -> URL {
    try await route.send(request) { attempt in
      attempts.mutate { $0.append(attempt) }
      if let error = failure(attempt.url!) { throw error }
      return attempt.url!
    }
  }

  func test_aRequestBuiltOnEitherAddressGoesOutOnTheCurrentBase() {
    let route = route()

    XCTAssertEqual(
      route.rebased(identity.appending(path: "/api/thumb/photos/a.dng")).absoluteString,
      "https://192.168.1.20:3443/api/thumb/photos/a.dng")

    route.useLAN(nil)

    XCTAssertEqual(route.baseURL, identity)
    XCTAssertEqual(
      route.rebased(URL(string: "https://192.168.1.20:3443/api/thumb/photos/a.dng?v=7")!)
        .absoluteString,
      "https://maple.example.com/api/thumb/photos/a.dng?v=7")
  }

  func test_anIdentityPathPrefixIsKeptWhenMovingOffTheLAN() {
    let route = CloudServerRoute(identity: URL(string: "https://example.com/maple/")!, lan: lan)
    route.useLAN(nil)

    XCTAssertEqual(
      route.rebased(URL(string: "https://192.168.1.20:3443/api/folders")!).absoluteString,
      "https://example.com/maple/api/folders")
  }

  func test_urlsForOtherHostsAreLeftAlone() {
    let route = route()
    let foreign = URL(string: "https://maple.example.com.other.net/api/folders")!

    XCTAssertEqual(route.rebased(foreign), foreign)
    XCTAssertEqual(
      route.rebased(URL(string: "https://192.168.1.20:34430/api/folders")!).absoluteString,
      "https://192.168.1.20:34430/api/folders")
  }

  func test_aLANThatCannotBeReachedIsMarkedDownReportedOnceAndTheRequestRetriedOnPublic()
    async throws
  {
    let reports = LockedValue<[URL]>([])
    let route = route(reports: reports)
    let attempts = LockedValue<[URLRequest]>([])
    let lanHost = lan.host

    let served = try await send(
      route, URLRequest(url: lan.appending(path: "/api/thumb/a")), recording: attempts
    ) { $0.host == lanHost ? URLError(.cannotConnectToHost) : nil }

    XCTAssertEqual(served.absoluteString, "https://maple.example.com/api/thumb/a")
    XCTAssertEqual(attempts.value.compactMap(\.url).map(\.host), [lan.host, identity.host])
    XCTAssertEqual(reports.value, [lan])
    XCTAssertEqual(route.baseURL, identity)

    let next = LockedValue<[URLRequest]>([])
    _ = try await send(
      route, URLRequest(url: lan.appending(path: "/api/thumb/b")), recording: next
    ) { $0.host == lanHost ? URLError(.cannotConnectToHost) : nil }
    XCTAssertEqual(
      next.value.compactMap(\.url).map(\.host), [identity.host], "later requests skip the dead LAN")
    XCTAssertEqual(reports.value, [lan], "one report per LAN outage")
  }

  func test_errorsFromAnAddressThatAnsweredDoNotFailOver() async {
    for error in [
      URLError(.cancelled), URLError(.serverCertificateUntrusted), URLError(.badServerResponse),
    ] {
      let reports = LockedValue<[URL]>([])
      let route = route(reports: reports)
      let attempts = LockedValue<[URLRequest]>([])

      do {
        _ = try await send(
          route, URLRequest(url: identity.appending(path: "/api/thumb/a")), recording: attempts
        ) { _ in error }
        XCTFail("\(error.code) should be rethrown")
      } catch {}

      XCTAssertEqual(attempts.value.compactMap(\.url).count, 1, "\(error.code)")
      XCTAssertEqual(reports.value, [], "\(error.code)")
      XCTAssertEqual(route.baseURL, lan, "\(error.code)")
    }
  }

  func test_aFailureOnThePublicAddressIsNotRetried() async {
    let route = route()
    route.useLAN(nil)
    let attempts = LockedValue<[URLRequest]>([])

    do {
      _ = try await send(
        route, URLRequest(url: lan.appending(path: "/api/thumb/a")), recording: attempts
      ) { _ in URLError(.cannotConnectToHost) }
      XCTFail("the public failure should be rethrown")
    } catch {}

    XCTAssertEqual(attempts.value.compactMap(\.url).map(\.host), [identity.host])
  }

  func test_aWriteThatMayHaveReachedTheServerIsNotSentTwice() async {
    let reports = LockedValue<[URL]>([])
    let route = route(reports: reports)
    let attempts = LockedValue<[URLRequest]>([])
    var trash = URLRequest(url: lan.appending(path: "/api/trash"))
    trash.httpMethod = "POST"

    do {
      _ = try await send(route, trash, recording: attempts) { _ in URLError(.timedOut) }
      XCTFail("a dropped POST should be rethrown")
    } catch {}

    XCTAssertEqual(attempts.value.compactMap(\.url).count, 1)
    XCTAssertEqual(reports.value, [lan], "the LAN is still marked down")
    XCTAssertEqual(route.baseURL, identity)
  }

  func test_aDroppedDeleteIsResentOnPublic() async throws {
    let reports = LockedValue<[URL]>([])
    let route = route(reports: reports)
    let attempts = LockedValue<[URLRequest]>([])
    let lanHost = lan.host
    var cancel = URLRequest(url: lan.appending(path: "/api/pano/jobs/pano-1"))
    cancel.httpMethod = "DELETE"

    _ = try await send(route, cancel, recording: attempts) {
      $0.host == lanHost ? URLError(.timedOut) : nil
    }

    XCTAssertEqual(attempts.value.map(\.url?.host), [lan.host, identity.host])
    XCTAssertEqual(attempts.value.map(\.httpMethod), ["DELETE", "DELETE"])
    XCTAssertEqual(reports.value, [lan])
  }

  func test_aWriteThatNeverConnectedIsResentOnPublic() async throws {
    let route = route()
    let attempts = LockedValue<[URLRequest]>([])
    let lanHost = lan.host
    var trash = URLRequest(url: lan.appending(path: "/api/trash"))
    trash.httpMethod = "POST"

    _ = try await send(route, trash, recording: attempts) {
      $0.host == lanHost ? URLError(.cannotConnectToHost) : nil
    }

    XCTAssertEqual(attempts.value.map(\.url?.host), [lan.host, identity.host])
    XCTAssertEqual(attempts.value.map(\.httpMethod), ["POST", "POST"])
  }

  func test_aFreshLANConfirmationClearsTheDownMark() async throws {
    let route = route()
    let lanHost = lan.host
    _ = try await send(
      route, URLRequest(url: lan.appending(path: "/api/thumb/a")),
      recording: LockedValue<[URLRequest]>([])
    ) { $0.host == lanHost ? URLError(.networkConnectionLost) : nil }
    XCTAssertEqual(route.baseURL, identity)

    route.useLAN(lan)

    XCTAssertEqual(route.baseURL, lan)
  }

  func test_aFailureOfARequestSentBeforeTheLANWasReconfirmedLeavesItUp() async throws {
    let reports = LockedValue<[URL]>([])
    let route = route(reports: reports)
    let lanHost = lan.host
    let attempts = LockedValue<[URLRequest]>([])

    let served = try await send(
      route, URLRequest(url: lan.appending(path: "/api/thumb/a")), recording: attempts
    ) { [lan] url in
      guard url.host == lanHost else { return nil }
      route.useLAN(lan)
      return URLError(.timedOut)
    }

    XCTAssertEqual(served.host, identity.host, "the read itself is still served")
    XCTAssertEqual(reports.value, [], "the stale failure is not reported")
    XCTAssertEqual(route.baseURL, lan)
  }

  func test_anHTTPSIdentityNeverTakesACleartextLANAddress() async throws {
    let cleartext = URL(string: "http://192.168.1.20:3000")!
    let route = CloudServerRoute(identity: identity, lan: cleartext)
    let attempts = LockedValue<[URLRequest]>([])

    XCTAssertEqual(route.baseURL, identity)
    _ = try await send(
      route, URLRequest(url: cleartext.appending(path: "/api/thumb/a")), recording: attempts
    ) { _ in nil }
    route.useLAN(cleartext)

    XCTAssertEqual(route.baseURL, identity)
    XCTAssertEqual(
      attempts.value.compactMap(\.url).map(\.absoluteString),
      ["https://maple.example.com/api/thumb/a"])
    XCTAssertEqual(
      route.rebased(cleartext.appending(path: "/api/video/fs")).absoluteString,
      "https://maple.example.com/api/video/fs")
  }

  func test_anHTTPIdentityMayUseACleartextLANAddress() {
    let route = CloudServerRoute(
      identity: URL(string: "http://maple.local:3000")!,
      lan: URL(string: "http://192.168.1.20:3000")!)

    XCTAssertEqual(route.baseURL.absoluteString, "http://192.168.1.20:3000")
  }
}
