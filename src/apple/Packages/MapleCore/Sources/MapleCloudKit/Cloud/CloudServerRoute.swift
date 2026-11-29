// CloudServerRoute.swift
//
// Which address one registered server's requests go to, decided per request
// rather than when a client is built (#6239). `LocalNetworkResolver`
// publishes each probe result here (`LocalNetworkResolver.route(for:)`), and
// an `AuthenticatedHTTPClient` built with the route moves every request it
// sends for this server onto the route's current base, whatever address the
// calling client was built with. A folder opened at home therefore follows
// the route when the device leaves the network, and back when it returns.
//
// When the LAN host cannot be reached at all (as opposed to answering with an
// HTTP error), the route marks the LAN down, reports it once so the resolver
// can re-probe, and resends that request on the public (identity) address —
// unless the request may already have reached the server and is neither a
// read nor a DELETE (both are safe to repeat).
// Each published result starts a new generation: a failure of a request sent
// before the latest publish says nothing about the address now in use, so it
// never marks a freshly confirmed LAN down.

import Foundation
import os

public final class CloudServerRoute: Sendable {
  let identity: URL
  private let identityOrigin: Origin?
  private let state: OSAllocatedUnfairLock<State>
  private let onLANDown: @Sendable (URL) -> Void

  private struct State {
    var lan: URL?
    var lanIsDown = false
    var generation = 0
    /// Every LAN address ever published, so a request built on one the route
    /// has since dropped is still recognised as this server's.
    var lanOrigins: [Origin] = []
  }

  init(identity: URL, lan: URL? = nil, onLANDown: @escaping @Sendable (URL) -> Void = { _ in }) {
    self.identity = identity
    self.identityOrigin = Origin(identity)
    self.onLANDown = onLANDown
    self.state = OSAllocatedUnfairLock(initialState: State())
    useLAN(lan)
  }

  var baseURL: URL {
    state.withLock { $0.lanIsDown ? nil : $0.lan } ?? identity
  }

  /// A confirmed LAN address, or nil when there is none. An HTTPS identity
  /// never takes a cleartext one (#4720).
  func useLAN(_ lan: URL?) {
    let admitted = lan.flatMap {
      AuthenticatedHTTPClient.mayCarryCredentials(to: $0, identity: identity) ? $0 : nil
    }
    let origin = lan.flatMap(Origin.init)
    state.withLock { state in
      state.lan = admitted
      state.lanIsDown = false
      state.generation += 1
      if let origin, !state.lanOrigins.contains(origin) { state.lanOrigins.append(origin) }
    }
  }

  /// The current LAN address answered a re-check: it keeps the address but
  /// starts a new generation and clears a failure seen since, like a publish.
  func reconfirm() {
    state.withLock { state in
      state.generation += 1
      state.lanIsDown = false
    }
  }

  /// False once a publish or re-check has superseded the failure that took `lan` down.
  func isDown(_ lan: URL) -> Bool {
    state.withLock { $0.lanIsDown && $0.lan == lan }
  }

  func rebased(_ url: URL) -> URL {
    address(of: url)?.on(baseURL) ?? url
  }

  func send<T>(
    _ request: URLRequest,
    isolation: isolated (any Actor)? = #isolation,
    _ attempt: (URLRequest) async throws -> T
  ) async throws -> T {
    guard let url = request.url, let address = address(of: url) else {
      return try await attempt(request)
    }
    let (lan, generation) = state.withLock { ($0.lanIsDown ? nil : $0.lan, $0.generation) }
    guard let lan else { return try await attempt(Self.moving(request, to: address, on: identity)) }
    do {
      return try await attempt(Self.moving(request, to: address, on: lan))
    } catch let error where Self.isUnreachable(error) {
      markDown(lan, sentIn: generation)
      guard Self.mayResend(request, after: error) else { throw error }
      return try await attempt(Self.moving(request, to: address, on: identity))
    }
  }

  private static let neverConnected: Set<URLError.Code> = [
    .cannotConnectToHost, .cannotFindHost, .dnsLookupFailed,
  ]
  private static let droppedMidRequest: Set<URLError.Code> = [.timedOut, .networkConnectionLost]

  static func isUnreachable(_ error: any Error) -> Bool {
    guard let code = (error as? URLError)?.code else { return false }
    return neverConnected.contains(code) || droppedMidRequest.contains(code)
  }

  static func mayResend(_ request: URLRequest, after error: any Error) -> Bool {
    let repeatable = ["GET", "HEAD", "DELETE"].contains(request.httpMethod?.uppercased() ?? "GET")
    return repeatable || (error as? URLError).map { neverConnected.contains($0.code) } == true
  }

  private func markDown(_ lan: URL, sentIn generation: Int) {
    let isFirstReport = state.withLock { state -> Bool in
      guard state.generation == generation, state.lan == lan, !state.lanIsDown else {
        return false
      }
      state.lanIsDown = true
      return true
    }
    if isFirstReport { onLANDown(lan) }
  }

  private func address(of url: URL) -> Address? {
    guard let components = URLComponents(url: url, resolvingAgainstBaseURL: false) else {
      return nil
    }
    let origins = [identityOrigin].compactMap { $0 } + state.withLock { $0.lanOrigins }
    return origins.lazy.compactMap { $0.address(of: components) }.first
  }

  private static func moving(_ request: URLRequest, to address: Address, on base: URL)
    -> URLRequest
  {
    guard let url = address.on(base) else { return request }
    var moved = request
    moved.url = url
    return moved
  }

  /// Scheme, host and port compared case-insensitively and with default
  /// ports filled in, plus the base path, so spellings of one address match.
  private struct Origin: Equatable, Sendable {
    let scheme: String
    let host: String
    let port: Int?
    let path: String

    init?(_ url: URL) {
      guard let components = URLComponents(url: url, resolvingAgainstBaseURL: false),
        let scheme = components.scheme?.lowercased(), let host = components.host?.lowercased()
      else { return nil }
      self.scheme = scheme
      self.host = host
      self.port = components.port ?? Self.defaultPorts[scheme]
      self.path = Self.trimmed(components.percentEncodedPath)
    }

    private static let defaultPorts = ["http": 80, "https": 443]

    static func trimmed(_ path: String) -> String {
      path.hasSuffix("/") ? String(path.dropLast()) : path
    }

    func address(of components: URLComponents) -> Address? {
      let urlScheme = components.scheme?.lowercased()
      guard urlScheme == scheme, components.host?.lowercased() == host,
        (components.port ?? urlScheme.flatMap { Self.defaultPorts[$0] }) == port,
        components.percentEncodedPath.hasPrefix(path)
      else { return nil }
      let rest = String(components.percentEncodedPath.dropFirst(path.count))
      guard rest.isEmpty || rest.hasPrefix("/") else { return nil }
      return Address(
        path: rest, query: components.percentEncodedQuery,
        fragment: components.percentEncodedFragment)
    }
  }

  /// The part of a request URL below the server's base.
  private struct Address {
    let path: String
    let query: String?
    let fragment: String?

    func on(_ base: URL) -> URL? {
      guard var components = URLComponents(url: base, resolvingAgainstBaseURL: false) else {
        return nil
      }
      components.percentEncodedPath = Origin.trimmed(components.percentEncodedPath) + path
      components.percentEncodedQuery = query
      components.percentEncodedFragment = fragment
      return components.url
    }
  }
}
