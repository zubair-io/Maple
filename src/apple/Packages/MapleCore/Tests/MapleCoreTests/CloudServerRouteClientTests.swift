// The route applies to every path `AuthenticatedHTTPClient` sends on, not
// only `data(for:)` (#6239).

import XCTest

@testable import MapleCloudKit
@testable import MapleCore

final class CloudServerRouteClientTests: XCTestCase {
  private let identity = URL(string: "https://maple.example.com")!
  private let lan = URL(string: "https://192.168.1.20:3443")!

  private func respond(_ request: URLRequest, status: Int, body: String = "{}") -> (
    Data, HTTPURLResponse
  ) {
    let response = HTTPURLResponse(
      url: request.url!, statusCode: status, httpVersion: "HTTP/1.1",
      headerFields: ["Content-Type": "application/json"])!
    return (Data(body.utf8), response)
  }

  func test_anUploadThatCannotReachTheLANIsSentToThePublicAddress() async throws {
    let lanHost = lan.host
    let sent = LockedValue<[String]>([])
    let session = URLSession.stubbedSequence(errorProvider: { request in
      sent.mutate { $0.append(request.url?.host ?? "") }
      return request.url?.host == lanHost ? URLError(.cannotConnectToHost) : nil
    }) { [self] in respond($0, status: 200) }
    let route = CloudServerRoute(identity: identity, lan: lan)
    let http = AuthenticatedHTTPClient(
      server: identity, urlSession: session,
      tokensProvider: { AuthTokens(access: "A1", refresh: "R1") },
      onTokensRefreshed: { _ in }, onSignOut: {}, route: route)
    let file = FileManager.default.temporaryDirectory
      .appending(path: "route-upload-\(UUID().uuidString).bin")
    try Data("chunk".utf8).write(to: file)
    defer { try? FileManager.default.removeItem(at: file) }
    var request = URLRequest(url: lan.appending(path: "/api/backup/chunk"))
    request.httpMethod = "PUT"

    let (_, response) = try await http.upload(for: request, fromFile: file)

    XCTAssertEqual((response as? HTTPURLResponse)?.statusCode, 200)
    XCTAssertEqual(sent.value, [lan.host, identity.host])
    XCTAssertEqual(route.baseURL, identity)
  }

  func test_aRetryAfterATokenRefreshFollowsTheRouteAndTheRefreshUsesTheIdentity() async throws {
    let lanHost = lan.host
    let lanIsUp = LockedValue(true)
    let sent = LockedValue<[String]>([])
    let session = URLSession.stubbedSequence(errorProvider: { request in
      sent.mutate { $0.append("\(request.url!.host!)\(request.url!.path)") }
      return request.url?.host == lanHost && !lanIsUp.value ? URLError(.cannotConnectToHost) : nil
    }) { [self] request in
      if request.url?.path == "/api/auth/refresh" {
        lanIsUp.value = false
        return respond(request, status: 200, body: #"{"access_token":"A2","refresh_token":"R2"}"#)
      }
      let isFresh = request.value(forHTTPHeaderField: "Authorization") == "Bearer A2"
      return respond(request, status: isFresh ? 200 : 401)
    }
    let tokens = LockedValue(AuthTokens(access: "A1", refresh: "R1"))
    let http = AuthenticatedHTTPClient(
      server: identity, urlSession: session,
      tokensProvider: { tokens.value }, onTokensRefreshed: { tokens.value = $0 }, onSignOut: {},
      route: CloudServerRoute(identity: identity, lan: lan))

    let (_, response) = try await http.data(
      for: URLRequest(url: identity.appending(path: "/api/folders")))

    XCTAssertEqual((response as? HTTPURLResponse)?.statusCode, 200)
    XCTAssertEqual(
      sent.value,
      [
        "192.168.1.20/api/folders", "maple.example.com/api/auth/refresh",
        "192.168.1.20/api/folders", "maple.example.com/api/folders",
      ])
    XCTAssertEqual(tokens.value.access, "A2")
  }
}
