// CloudServerRoute.swift
//
// Which address one registered server's requests go to, decided per
// request rather than when a client is built (#6239). `LocalNetworkResolver`
// publishes each confirmed LAN address here; an `AuthenticatedHTTPClient`
// that carries the route moves every request it sends for this server onto
// the route's current base, so a folder opened at home follows the route
// once the device leaves the network instead of asking a dead LAN address
// until the folder is rebuilt.
//
// A connection-level failure against the LAN address (the host cannot be
// reached at all, as opposed to an HTTP error status) marks the LAN route
// down, reports it once so the resolver can re-probe, and retries that one
// request on the public (identity) address.

import Foundation
import os

public final class CloudServerRoute: Sendable {
  /// The public, registry-key URL. Always reachable from outside the LAN,
  /// and the address every failover lands on.
  public let identity: URL
  private let state: OSAllocatedUnfairLock<State>
  private let onLANDown: @Sendable (URL) -> Void

  private struct State {
    var lan: URL?
    var lanIsDown = false
    /// Every LAN base ever published, so a request built on an address the
    /// route has since dropped is still recognised as this server's.
    var lanBases: [String] = []
  }

  public init(
    identity: URL, lan: URL? = nil, onLANDown: @escaping @Sendable (URL) -> Void = { _ in }
  ) {
    self.identity = identity
    self.onLANDown = onLANDown
    self.state = OSAllocatedUnfairLock(initialState: State())
    useLAN(lan)
  }

  /// The base the next request goes to: the LAN address while it is
  /// published and not marked down, otherwise the identity.
  public var baseURL: URL {
    usableLAN() ?? identity
  }

  /// Publishes the resolver's latest finding: a confirmed LAN address, or
  /// nil when there is none. A fresh confirmation clears a down mark.
  public func useLAN(_ lan: URL?) {
    let admitted = lan.flatMap { Self.keepsTLS(identity: identity, lan: $0) ? $0 : nil }
    let base = lan.map(Self.base)
    state.withLock { state in
      state.lan = admitted
      state.lanIsDown = false
      if let base, !state.lanBases.contains(base) { state.lanBases.append(base) }
    }
  }

  /// `url` moved onto the current base when it addresses this server by
  /// either of its addresses; any other URL is returned unchanged.
  public func rebased(_ url: URL) -> URL {
    suffix(of: url).flatMap { Self.join(baseURL, $0) } ?? url
  }

  /// Sends `request` on the current base. When the LAN address cannot be
  /// reached, marks it down and sends the request once more on the identity.
  public func send<T>(
    _ request: URLRequest,
    isolation: isolated (any Actor)? = #isolation,
    _ attempt: (URLRequest) async throws -> T
  ) async throws -> T {
    guard let url = request.url, let suffix = suffix(of: url) else {
      return try await attempt(request)
    }
    guard let lan = usableLAN() else {
      return try await attempt(Self.request(request, on: identity, suffix: suffix))
    }
    do {
      return try await attempt(Self.request(request, on: lan, suffix: suffix))
    } catch let error where Self.isUnreachable(error) {
      markDown(lan)
      guard Self.mayResend(request, after: error) else { throw error }
      return try await attempt(Self.request(request, on: identity, suffix: suffix))
    }
  }

  private static let neverConnected: Set<URLError.Code> = [
    .cannotConnectToHost, .cannotFindHost, .dnsLookupFailed,
  ]
  private static let droppedMidRequest: Set<URLError.Code> = [.timedOut, .networkConnectionLost]

  /// The host could not be reached. An HTTP error status, a cancellation or
  /// a TLS failure means the address answered, so none of those fail over.
  static func isUnreachable(_ error: any Error) -> Bool {
    guard let code = (error as? URLError)?.code else { return false }
    return neverConnected.contains(code) || droppedMidRequest.contains(code)
  }

  /// A request that may have reached the server before the connection
  /// dropped is resent only when sending it twice is harmless.
  static func mayResend(_ request: URLRequest, after error: any Error) -> Bool {
    let reads = ["GET", "HEAD"].contains(request.httpMethod?.uppercased() ?? "GET")
    return reads || (error as? URLError).map { neverConnected.contains($0.code) } == true
  }

  /// An HTTPS identity's bearer and photo bytes stay under TLS (#4720), so
  /// its route never takes a cleartext LAN address.
  static func keepsTLS(identity: URL, lan: URL) -> Bool {
    identity.scheme?.lowercased() != "https" || lan.scheme?.lowercased() == "https"
  }

  private func usableLAN() -> URL? {
    state.withLock { $0.lanIsDown ? nil : $0.lan }
  }

  private func markDown(_ lan: URL) {
    let isFirstReport = state.withLock { state -> Bool in
      guard state.lan == lan, !state.lanIsDown else { return false }
      state.lanIsDown = true
      return true
    }
    if isFirstReport { onLANDown(lan) }
  }

  private func suffix(of url: URL) -> String? {
    let absolute = url.absoluteString
    let bases = [Self.base(identity)] + state.withLock { $0.lanBases }
    return bases.lazy.compactMap { base -> String? in
      guard absolute.hasPrefix(base) else { return nil }
      let rest = String(absolute.dropFirst(base.count))
      let endsAtBoundary = rest.first.map { "/?#".contains($0) } ?? true
      return endsAtBoundary ? rest : nil
    }.first
  }

  private static func base(_ url: URL) -> String {
    let absolute = url.absoluteString
    return absolute.hasSuffix("/") ? String(absolute.dropLast()) : absolute
  }

  private static func join(_ base: URL, _ suffix: String) -> URL? {
    URL(string: Self.base(base) + suffix)
  }

  private static func request(_ request: URLRequest, on base: URL, suffix: String) -> URLRequest {
    guard let url = join(base, suffix) else { return request }
    var moved = request
    moved.url = url
    return moved
  }
}
