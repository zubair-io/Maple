import XCTest

@testable import MapleCloudKit

@MainActor
final class LocalNetworkRouteFailoverTests: XCTestCase {
  private let identity = URL(string: "https://maple.example.com")!
  private let lan = URL(string: "https://192.168.1.20:3443")!

  private func connectedResolver(_ status: StatusGate) async -> LocalNetworkResolver {
    let identity = identity
    let resolver = LocalNetworkResolver(
      statusProvider: { identity, _ in await status.provide(for: identity) },
      routeConfirmer: { _, _ in true },
      pathChanges: nil, registeredServers: { [identity] })
    let launch = Task { await resolver.resolve(identity: identity) }
    let started = await status.waitForCalls(1)
    XCTAssertTrue(started)
    await status.release(call: 1, with: lan)
    await launch.value
    return resolver
  }

  private func thumbOverADeadLAN(_ route: CloudServerRoute) async throws -> URL {
    let lanHost = lan.host
    return try await route.send(URLRequest(url: lan.appending(path: "/api/thumb/photos/a.dng"))) {
      request in
      if request.url?.host == lanHost { throw URLError(.cannotConnectToHost) }
      return request.url!
    }
  }

  private func settle(_ resolver: LocalNetworkResolver) async {
    _ = await resolver.settledEffectiveURL(for: identity, waitingAtMost: .seconds(5))
  }

  func test_theRouteFollowsTheResolversConfirmedLAN() async {
    let status = StatusGate()
    let resolver = await connectedResolver(status)

    XCTAssertEqual(resolver.route(for: identity).baseURL, lan)
    XCTAssertTrue(resolver.route(for: identity) === resolver.route(for: identity))
  }

  func test_aDeadLANSeenByARequestFallsBackToTheIdentityAndReprobesOnce() async throws {
    let status = StatusGate()
    let resolver = await connectedResolver(status)
    let route = resolver.route(for: identity)

    let served = try await thumbOverADeadLAN(route)
    XCTAssertEqual(served.host, identity.host)
    _ = try await thumbOverADeadLAN(route)

    let reprobed = await status.waitForCalls(2)
    XCTAssertTrue(reprobed)
    XCTAssertEqual(resolver.effectiveURL(for: identity), identity)
    XCTAssertEqual(resolver.status(for: identity)?.isConnectedLocally, false)

    await status.release(call: 2, with: identity)
    await settle(resolver)

    XCTAssertEqual(route.baseURL, identity)
    let probes = await status.calls
    XCTAssertEqual(probes, 2, "one re-probe for the outage")
  }

  func test_aReprobeThatReachesTheLANAgainPutsTheRouteBackOnIt() async throws {
    let status = StatusGate()
    let resolver = await connectedResolver(status)
    let route = resolver.route(for: identity)

    _ = try await thumbOverADeadLAN(route)
    let reprobed = await status.waitForCalls(2)
    XCTAssertTrue(reprobed)
    await status.release(call: 2, with: lan)
    await settle(resolver)

    XCTAssertEqual(route.baseURL, lan)
    XCTAssertEqual(resolver.effectiveURL(for: identity), lan)
  }

  func test_aDeadLANWhileInactiveFallsBackWithoutProbing() async throws {
    let status = StatusGate()
    let resolver = await connectedResolver(status)
    resolver.appActivityChanged(false)

    _ = try await thumbOverADeadLAN(resolver.route(for: identity))
    let fellBack = await pollUntil { resolver.effectiveURL(for: self.identity) == self.identity }

    XCTAssertTrue(fellBack)
    let probes = await status.calls
    XCTAssertEqual(probes, 1, "no Local Network probe with nothing on screen")
  }
}
