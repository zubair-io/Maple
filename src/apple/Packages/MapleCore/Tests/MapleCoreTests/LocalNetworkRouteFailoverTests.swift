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

    resolver.appActivityChanged(true)

    let reprobedOnActivation = await status.waitForCalls(2)
    XCTAssertTrue(reprobedOnActivation)
    await status.release(call: 2, with: lan)
    await settle(resolver)
    XCTAssertEqual(resolver.route(for: identity).baseURL, lan)
  }

  func test_requestsTimingOutAfterTheLANWasReconfirmedDoNotTakeItDownAgain() async throws {
    let status = StatusGate()
    let resolver = await connectedResolver(status)
    let route = resolver.route(for: identity)
    let held = HeldRequests()
    let lanHost = lan.host
    let inFlight = (0..<8).map { index in
      Task { @MainActor [lan] in
        try await route.send(URLRequest(url: lan.appending(path: "/api/thumb/\(index)"))) {
          request in
          if request.url?.host == lanHost {
            await held.hold()
            throw URLError(.timedOut)
          }
          return request.url!
        }
      }
    }
    let allHeld = await pollUntil { held.count == inFlight.count }
    XCTAssertTrue(allHeld)

    held.releaseOne()
    let reprobed = await status.waitForCalls(2)
    XCTAssertTrue(reprobed)
    await status.release(call: 2, with: lan)
    await settle(resolver)
    XCTAssertEqual(route.baseURL, lan)

    held.releaseAll()
    for request in inFlight {
      let served = try await request.value
      XCTAssertEqual(served.host, identity.host)
    }
    await settle(resolver)

    XCTAssertEqual(route.baseURL, lan, "stale timeouts leave the reconfirmed LAN up")
    let probes = await status.calls
    XCTAssertEqual(probes, 2, "exactly one re-probe")
  }

  func test_aRequestTimingOutAfterANetworkChangeReconfirmedTheLANLeavesItUp() async throws {
    let status = StatusGate()
    let confirmations = LockedValue(0)
    let identity = identity
    let resolver = LocalNetworkResolver(
      statusProvider: { identity, _ in await status.provide(for: identity) },
      routeConfirmer: { _, _ in
        confirmations.mutate { $0 += 1 }
        return true
      },
      pathChanges: nil, registeredServers: { [identity] }, pathDebounce: .milliseconds(1))
    let launch = Task { await resolver.resolve(identity: identity) }
    let started = await status.waitForCalls(1)
    XCTAssertTrue(started)
    await status.release(call: 1, with: lan)
    await launch.value
    let route = resolver.route(for: identity)
    let held = HeldRequests()
    let lanHost = lan.host
    let inFlight = Task { @MainActor [lan] in
      try await route.send(URLRequest(url: lan.appending(path: "/api/thumb/a"))) { request in
        if request.url?.host == lanHost {
          await held.hold()
          throw URLError(.timedOut)
        }
        return request.url!
      }
    }
    let isHeld = await pollUntil { held.count == 1 }
    XCTAssertTrue(isHeld)

    resolver.networkPathChanged()
    let confirmed = await pollUntil { confirmations.value == 1 }
    XCTAssertTrue(confirmed)
    await settle(resolver)
    held.releaseAll()
    let served = try await inFlight.value
    await settle(resolver)

    XCTAssertEqual(served.host, identity.host, "the stale read is still served")
    XCTAssertEqual(route.baseURL, lan, "the reconfirmed LAN stays up")
    let probes = await status.calls
    XCTAssertEqual(probes, 1, "no rediscovery after the stale timeout")
  }

  func test_aLANFailureReportStillQueuedWhenARecheckConfirmsTheLANIsIgnored() async throws {
    let status = StatusGate()
    let resolver = await connectedResolver(status)
    let route = resolver.route(for: identity)
    let lanHost = lan.host

    let served = try await route.send(URLRequest(url: lan.appending(path: "/api/thumb/a"))) {
      request in
      if request.url?.host == lanHost { throw URLError(.cannotConnectToHost) }
      route.reconfirm()
      return request.url!
    }
    _ = await pollUntil(timeout: .milliseconds(200)) { false }
    await settle(resolver)

    XCTAssertEqual(served.host, identity.host)
    XCTAssertEqual(route.baseURL, lan, "the confirmation outranks the queued failure")
    XCTAssertEqual(resolver.effectiveURL(for: identity), lan)
    XCTAssertEqual(resolver.status(for: identity)?.isConnectedLocally, true)
    let probes = await status.calls
    XCTAssertEqual(probes, 1, "no rediscovery for a failure the confirmation superseded")
  }

  func test_aVariantSpellingOfTheIdentityGetsTheSameRoute() async {
    let status = StatusGate()
    let resolver = await connectedResolver(status)
    let variant = resolver.route(for: URL(string: "HTTPS://Maple.Example.com/")!)

    XCTAssertTrue(variant === resolver.route(for: identity))
    XCTAssertEqual(
      variant.rebased(URL(string: "https://MAPLE.example.com:443/api/folders")!).absoluteString,
      "https://192.168.1.20:3443/api/folders")
  }
}

/// Requests parked mid-flight until the test lets them fail.
private final class HeldRequests: @unchecked Sendable {
  private let lock = NSLock()
  private var parked: [CheckedContinuation<Void, Never>] = []

  var count: Int { lock.withLock { parked.count } }

  func hold() async {
    await withCheckedContinuation { continuation in lock.withLock { parked.append(continuation) } }
  }

  func releaseOne() {
    lock.withLock { parked.isEmpty ? nil : parked.removeFirst() }?.resume()
  }

  func releaseAll() {
    let released = lock.withLock { () -> [CheckedContinuation<Void, Never>] in
      defer { parked = [] }
      return parked
    }
    for continuation in released { continuation.resume() }
  }
}
