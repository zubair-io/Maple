// src/apple/Packages/MapleCore/Sources/MapleCore/Auth/AuthenticatedHTTPClient.swift
import Foundation
import OSLog

#if canImport(Darwin)
  import Darwin
#endif

/// Logger for the cloud HTTP layer. View live in Xcode's debug console
/// or via Console.app filtering on subsystem `app.justmaple.aperture.cloud`
/// category `http`. Verbose bodies are at `.debug` level so they're
/// visible in development but stripped from release archives.
public let cloudHTTPLogger = Logger(
  subsystem: "app.justmaple.aperture.cloud",
  category: "http"
)

public protocol AuthenticatedRefreshExecutor: Sendable {
  func execute(
    _ operation: @escaping AuthenticatedHTTPClient.RefreshOperation
  ) async throws -> AuthTokens
}

public struct DirectAuthenticatedRefreshExecutor: AuthenticatedRefreshExecutor {
  public init() {}

  public func execute(
    _ operation: @escaping AuthenticatedHTTPClient.RefreshOperation
  ) async throws -> AuthTokens {
    try await operation()
  }
}

public actor AuthenticatedHTTPClient {
  public typealias RefreshOperation = @Sendable () async throws -> AuthTokens

  public enum AuthenticationError: Error, Equatable {
    case notAuthenticated
    case temporarilyUnavailable
  }
  private let server: URL
  private let urlSession: URLSession
  private lazy var uncachedURLSession: URLSession = {
    let configuration = urlSession.configuration
    configuration.urlCache = nil
    return URLSession(configuration: configuration)
  }()
  private let tokensProvider: () -> AuthTokens?
  private let onTokensRefreshed: (AuthTokens) throws -> Void
  private let onSignOut: () -> Void
  private let refreshExecutor: any AuthenticatedRefreshExecutor
  private let route: CloudServerRoute?
  private var inflightRefresh: Task<AuthTokens, Error>?

  public init(
    server: URL, urlSession: URLSession,
    tokensProvider: @escaping () -> AuthTokens?,
    onTokensRefreshed: @escaping (AuthTokens) throws -> Void,
    onSignOut: @escaping () -> Void,
    refreshExecutor: any AuthenticatedRefreshExecutor =
      DirectAuthenticatedRefreshExecutor(),
    route: CloudServerRoute? = nil
  ) {
    self.server = server
    self.urlSession = urlSession
    self.tokensProvider = tokensProvider
    self.onTokensRefreshed = onTokensRefreshed
    self.onSignOut = onSignOut
    self.refreshExecutor = refreshExecutor
    self.route = route
  }

  /// `url` on the server's current address, for transports such as AVPlayer
  /// that send a URL themselves instead of going through this client.
  public nonisolated func routedURL(_ url: URL) -> URL {
    route?.rebased(url) ?? url
  }

  /// Sends `request` on the route's current base (`CloudServerRoute`),
  /// logging the URL that actually goes out.
  private func send<T>(
    _ request: URLRequest, attempt: Int, _ transport: (URLRequest) async throws -> T
  ) async throws -> T {
    func logged(_ routed: URLRequest) async throws -> T {
      Self.logRequest(routed, attempt: attempt)
      return try await transport(routed)
    }
    guard let route else { return try await logged(request) }
    return try await route.send(request, logged)
  }

  private func exchange(
    _ request: URLRequest, attempt: Int,
    _ transport: (URLRequest) async throws -> (Data, URLResponse)
  ) async throws -> (Data, URLResponse) {
    try await send(request, attempt: attempt) { routed in
      let (data, response) = try await transport(routed)
      Self.logResponse(response, data: data, request: routed)
      return (data, response)
    }
  }

  /// Sample client for SwiftUI `#Preview` blocks. Points at an unreachable
  /// example URL with a no-op token provider; any network call fails fast,
  /// which is the intended behaviour for previews. Issue #139.
  ///
  /// Uses an ephemeral `URLSession` with a 2-second request timeout so a
  /// preview that accidentally triggers a real request doesn't sit on
  /// `URLSession.shared`'s default 60-second timeout (which would freeze
  /// Xcode's preview canvas).
  public static func preview(
    server: URL = URL(string: "https://preview.maple.invalid")!
  ) -> AuthenticatedHTTPClient {
    let config = URLSessionConfiguration.ephemeral
    config.timeoutIntervalForRequest = 2
    config.timeoutIntervalForResource = 2
    return AuthenticatedHTTPClient(
      server: server,
      urlSession: URLSession(configuration: config),
      tokensProvider: { nil },
      onTokensRefreshed: { _ in },
      onSignOut: {}
    )
  }

  public func data(for request: URLRequest) async throws -> (Data, URLResponse) {
    try await data(for: request, using: urlSession)
  }

  /// For a payload the caller keeps in its own cache, so the session's
  /// `URLCache` would only hold a second copy of every response. Same
  /// configuration as the main session, minus the response cache.
  public func dataWithoutResponseCache(for request: URLRequest) async throws -> (
    Data, URLResponse
  ) {
    try await data(for: request, using: uncachedURLSession)
  }

  private func data(for request: URLRequest, using session: URLSession) async throws -> (
    Data, URLResponse
  ) {
    let tokens = try await requiredTokensForRequest()
    let (data, resp) = try await exchange(request, attempt: 1) {
      try await dataOnce(request: inject($0, tokens: tokens), using: session)
    }

    if (resp as? HTTPURLResponse)?.statusCode != 401 { return (data, resp) }

    cloudHTTPLogger.info("401 — attempting token refresh")
    // Refresh from the tokens that signed THIS request, never from a
    // re-read of the provider: another process's `TokenStore.save` can
    // leave the Keychain item momentarily absent, and treating that nil
    // as "signed out" signed the user out everywhere (#4716). The only
    // sign-out here is a terminal refresh rejection, taken under the
    // cross-process refresh lock.
    let fresh: AuthTokens
    do { fresh = try await refresh(refresh: tokens.refresh) } catch let e as URLError {
      // Transport-level failure during refresh — the user went offline
      // mid-flight. Surface the URLError to the caller so it can fall
      // back to its own cache instead of treating this as a sign-out.
      // Tokens stay in the Keychain; next time we have network we'll
      // try again.
      cloudHTTPLogger.error(
        "token refresh network error: \(e.localizedDescription, privacy: .public)")
      throw e
    } catch let e as AuthClientError where e.isNetworkFailure {
      // Defensive: if refresh is ever routed through AuthClient (which
      // wraps URLError into AuthClientError.network) the URLError catch
      // above stops matching. Re-throw network failures here so we
      // don't silently sign the user out the moment that refactor lands.
      cloudHTTPLogger.error(
        "token refresh network error: \(e.localizedDescription, privacy: .public)")
      throw e
    } catch RefreshFailure.terminal {
      cloudHTTPLogger.error("token refresh terminally rejected")
      onSignOut()
      return (data, resp)
    } catch RefreshFailure.cancelled {
      cloudHTTPLogger.notice("token refresh cancelled — credentials were cleared in flight")
      return (data, resp)
    } catch {
      cloudHTTPLogger.error("token refresh failed: \(error.localizedDescription, privacy: .public)")
      throw AuthenticationError.temporarilyUnavailable
    }
    return try await exchange(request, attempt: 2) {
      try await dataOnce(request: inject($0, tokens: fresh), using: session)
    }
  }

  /// Sentinel thrown by the refresh task when the refresh endpoint
  /// returns a non-200 response. We use a distinct error type from
  /// URLError so the caller can tell "refresh said no" (sign-out is
  /// correct) from "refresh couldn't reach the server" (keep tokens).
  private enum RefreshFailure: Error {
    case terminal
    case transient
    /// Credentials vanished under the refresh lock — already signed out.
    case cancelled
  }

  /// Hits `/api/auth/refresh` directly through `urlSession`, NOT through
  /// `AuthClient` — by contract, transport failures here surface as a
  /// bare `URLError` (and only as a `URLError`), which the caller
  /// distinguishes from a server-side rejection (`RefreshRejected`) to
  /// decide whether to sign out. If you route this through `AuthClient`
  /// in the future, update the caller's catch ladder to handle
  /// `AuthClientError.network` as a transport failure too — there is
  /// already a defensive catch upstream so the change won't silently
  /// break, but the contract here is "URLError = transport."
  private func refresh(refresh refreshToken: String) async throws -> AuthTokens {
    // Persistence is inside the shared task, before the cross-process lock is
    // released. Every waiter therefore observes either one durably persisted
    // rotation or the same persistence error; none can use the new access token
    // early, and N concurrent 401s still produce exactly one Keychain write.
    if let t = inflightRefresh { return try await t.value }
    let server = self.server
    let urlSession = self.urlSession
    let tokensProvider = self.tokensProvider
    let onTokensRefreshed = self.onTokensRefreshed
    let refreshExecutor = self.refreshExecutor
    let task = Task { () throws -> AuthTokens in
      try await refreshExecutor.execute {
        try await TokenStore.withRefreshLock(server: server) {
          // A different Apple process may have rotated while this process waited
          // for the App Group lock. Adopt that generation instead of replaying the
          // predecessor refresh token.
          // A nil read HERE, under the lock and after #4716 made `save`
          // update-in-place, is not a rotation window: the credentials were
          // deliberately cleared (sign-out, server removed) while this
          // request was in flight. Refreshing the captured token would
          // re-persist them, so stop instead.
          guard let latest = tokensProvider() else { throw RefreshFailure.cancelled }
          var effectiveRefreshToken = refreshToken
          if latest.refresh != refreshToken {
            if !Self.accessTokenIsExpired(latest.access, skew: 0) {
              return latest
            }
            // The other process rotated long enough ago that its access token is
            // already expired too. Refresh from that newer generation, never the
            // predecessor this process originally read.
            effectiveRefreshToken = latest.refresh
          }
          var req = URLRequest(url: server.appending(path: "/api/auth/refresh"))
          req.httpMethod = "POST"
          req.setValue("application/json", forHTTPHeaderField: "Content-Type")
          req.httpBody = try JSONSerialization.data(withJSONObject: [
            "refresh_token": effectiveRefreshToken
          ])
          let (data, resp) = try await urlSession.data(for: req)
          guard let http = resp as? HTTPURLResponse else { throw RefreshFailure.transient }
          if http.statusCode == 401 { throw RefreshFailure.terminal }
          guard http.statusCode == 200 else { throw RefreshFailure.transient }
          // The rotated refresh token rides the JSON body for native (Keychain)
          // clients — we have no cookie jar. `refresh_token` is decoded as optional
          // purely as a safety net: a server that ever omits it (e.g. legacy
          // cookie-only rotation) must not make the decode throw and escalate into a
          // sign-out. When absent we keep the token we presented.
          struct R: Decodable {
            // swift-format-ignore: AlwaysUseLowerCamelCase
            let access_token: String
            // swift-format-ignore: AlwaysUseLowerCamelCase
            let refresh_token: String?
          }
          let r = try JSONDecoder().decode(R.self, from: data)
          let tokens = AuthTokens(
            access: r.access_token,
            refresh: r.refresh_token ?? effectiveRefreshToken
          )
          // Rotation consumes the old refresh token server-side. Do not expose the
          // replacement or release the refresh lock until it is durably persisted;
          // otherwise this launch appears healthy while the next launch replays the
          // dead predecessor and forces the user to pair again.
          //
          // Unless the stored generation moved while the refresh round trip
          // was in flight — cleared by a sign-out, or replaced by a fresh
          // pairing: persisting now would write this (now obsolete) rotation
          // over it, so drop it instead (#4716).
          guard let stored = tokensProvider(), stored.refresh == effectiveRefreshToken else {
            throw RefreshFailure.cancelled
          }
          try onTokensRefreshed(tokens)
          return tokens
        }
      }
    }
    inflightRefresh = task
    defer { inflightRefresh = nil }
    return try await task.value
  }

  /// Returns a copy of `req` with the current access token injected as a
  /// Bearer Authorization header. Public so callers that bypass `data(for:)`
  /// — notably `URLSession.download(for:)` paths — can still authenticate.
  /// Proactively refreshes an already-expired token first (see
  /// `tokensForRequest`), so a token snapshot handed to a caller that can't
  /// retry-on-401 is still live.
  public func inject(_ req: URLRequest) async throws -> URLRequest {
    inject(req, tokens: try await requiredTokensForRequest())
  }

  /// Seconds of clock skew: refresh proactively when the access token is within
  /// this window of (or already past) its `exp`, so we don't dispatch a request
  /// we already know the server will 401. The reactive 401 path below remains
  /// the safety net for tokens the server rejects early.
  private static let proactiveRefreshSkew: TimeInterval = 60

  /// The freshest tokens to sign the next request with. If the current access
  /// token is expired (within skew), refresh once — single-flight — and persist
  /// the rotation before returning it. Any refresh failure falls back to the
  /// current tokens: a transient proactive-refresh failure must never block the
  /// request or sign the user out; the reactive 401 handler covers that case.
  private func tokensForRequest() async -> AuthTokens? {
    guard let current = tokensProvider() else { return nil }
    guard Self.accessTokenIsExpired(current.access, skew: Self.proactiveRefreshSkew) else {
      return current
    }
    cloudHTTPLogger.info("access token within expiry skew — proactive refresh")
    guard let fresh = try? await refresh(refresh: current.refresh) else { return current }
    return fresh
  }

  private func requiredTokensForRequest() async throws -> AuthTokens {
    guard let current = tokensProvider() else {
      throw AuthenticationError.notAuthenticated
    }
    guard Self.accessTokenIsExpired(current.access, skew: Self.proactiveRefreshSkew) else {
      return current
    }
    do {
      return try await refresh(refresh: current.refresh)
    } catch let error as URLError {
      cloudHTTPLogger.error(
        "proactive refresh unavailable: \(error.localizedDescription, privacy: .public)")
      throw AuthenticationError.temporarilyUnavailable
    } catch RefreshFailure.terminal {
      onSignOut()
      throw AuthenticationError.notAuthenticated
    } catch RefreshFailure.cancelled {
      throw AuthenticationError.notAuthenticated
    } catch {
      cloudHTTPLogger.error(
        "proactive refresh rejected: \(error.localizedDescription, privacy: .public)")
      throw AuthenticationError.temporarilyUnavailable
    }
  }

  /// A fresh access token for transports such as AVPlayer that cannot attach
  /// the client's Authorization header to their range requests.
  public func accessTokenForURL() async throws -> String {
    (try await requiredTokensForRequest()).access
  }

  /// True when the JWT's `exp` claim is within `skew` seconds of now (or past).
  /// Returns false for any token whose payload can't be parsed for a numeric
  /// `exp` — an opaque/legacy token is left to the reactive 401 path rather than
  /// eagerly refreshed. Signature is NOT verified (the client holds no secret);
  /// `exp` is advisory scheduling only, and the server re-validates every token.
  static func accessTokenIsExpired(_ jwt: String, skew: TimeInterval) -> Bool {
    let parts = jwt.split(separator: ".")
    guard parts.count >= 2,
      let payload = base64URLDecode(String(parts[1])),
      let obj = try? JSONSerialization.jsonObject(with: payload) as? [String: Any],
      let exp = (obj["exp"] as? NSNumber)?.doubleValue
    else { return false }
    return Date().timeIntervalSince1970 + skew >= exp
  }

  private static func base64URLDecode(_ s: String) -> Data? {
    var b = s.replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
    let remainder = b.count % 4
    if remainder != 0 { b += String(repeating: "=", count: 4 - remainder) }
    return Data(base64Encoded: b)
  }

  private func inject(_ req: URLRequest, tokens: AuthTokens?) -> URLRequest {
    var r = req
    guard Self.mayCarryCredentials(to: req.url, identity: server) else {
      cloudHTTPLogger.error(
        "refusing to send a bearer for an HTTPS identity over cleartext to \(req.url?.host ?? "?", privacy: .public)"
      )
      // A caller may hand back a request it already had signed; the
      // invariant holds for the request we actually send, not just the
      // header we would have added.
      r.setValue(nil, forHTTPHeaderField: "Authorization")
      return r
    }
    guard let t = tokens else { return r }
    r.setValue("Bearer \(t.access)", forHTTPHeaderField: "Authorization")
    return r
  }

  /// A bearer issued by an HTTPS identity rides only TLS requests, whatever
  /// host they target (#4720): a plain-HTTP LAN candidate is unverifiable, so
  /// a token sent there is replayable against the real server. An HTTP
  /// identity (local development) has nothing to downgrade from.
  static func mayCarryCredentials(to url: URL?, identity: URL) -> Bool {
    identity.scheme?.lowercased() != "https" || url?.scheme?.lowercased() == "https"
  }

  /// Run `block` once with an authenticated request. If the response is
  /// 401, refresh tokens (single-flight) and retry the block once with a
  /// freshly-authenticated request. Used by code paths that can't go
  /// through `data(for:)` because they need a non-buffered transport
  /// (`URLSession.download(for:)`).
  ///
  /// `block` receives the injected request and must return its response;
  /// the generic `T` is whatever payload kind the caller's transport
  /// yields (`Data` for `URLSession.data`, `URL` for `URLSession.download`).
  public func refreshIfNeededAndRetry<T>(
    request: URLRequest,
    _ block: (URLRequest) async throws -> (T, URLResponse)
  ) async throws -> (T, URLResponse) {
    let tokens = try await requiredTokensForRequest()
    let (payload, resp) = try await send(request, attempt: 1) {
      try await block(inject($0, tokens: tokens))
    }
    if (resp as? HTTPURLResponse)?.statusCode != 401 { return (payload, resp) }

    cloudHTTPLogger.info("401 — attempting token refresh (download path)")
    let fresh: AuthTokens
    do { fresh = try await refresh(refresh: tokens.refresh) } catch let e as URLError {
      cloudHTTPLogger.error(
        "token refresh network error: \(e.localizedDescription, privacy: .public)")
      throw e
    } catch let e as AuthClientError where e.isNetworkFailure {
      cloudHTTPLogger.error(
        "token refresh network error: \(e.localizedDescription, privacy: .public)")
      throw e
    } catch RefreshFailure.terminal {
      cloudHTTPLogger.error("token refresh terminally rejected")
      onSignOut()
      return (payload, resp)
    } catch RefreshFailure.cancelled {
      cloudHTTPLogger.notice("token refresh cancelled — credentials were cleared in flight")
      return (payload, resp)
    } catch {
      cloudHTTPLogger.error("token refresh failed: \(error.localizedDescription, privacy: .public)")
      throw AuthenticationError.temporarilyUnavailable
    }
    return try await send(request, attempt: 2) { try await block(inject($0, tokens: fresh)) }
  }

  private func dataOnce(request: URLRequest, using session: URLSession) async throws -> (
    Data, URLResponse
  ) {
    try await session.data(for: request)
  }

  /// Streaming upload variant. Same refresh-on-401 contract as `data(for:)`
  /// but routes through `URLSession.upload(for:fromFile:)` so the request
  /// body never has to be loaded into memory. Used by the File Provider
  /// extension's drag-in upload path.
  public func upload(for request: URLRequest, fromFile fileURL: URL) async throws -> (
    Data, URLResponse
  ) {
    let tokens = try await requiredTokensForRequest()
    let (data, resp) = try await exchange(request, attempt: 1) {
      try await urlSession.upload(for: inject($0, tokens: tokens), fromFile: fileURL)
    }

    if (resp as? HTTPURLResponse)?.statusCode != 401 { return (data, resp) }

    cloudHTTPLogger.info("401 — attempting token refresh (upload)")
    let fresh: AuthTokens
    do { fresh = try await refresh(refresh: tokens.refresh) } catch let e as URLError {
      cloudHTTPLogger.error(
        "token refresh network error: \(e.localizedDescription, privacy: .public)")
      throw e
    } catch let e as AuthClientError where e.isNetworkFailure {
      cloudHTTPLogger.error(
        "token refresh network error: \(e.localizedDescription, privacy: .public)")
      throw e
    } catch RefreshFailure.terminal {
      cloudHTTPLogger.error("token refresh terminally rejected")
      onSignOut()
      return (data, resp)
    } catch RefreshFailure.cancelled {
      cloudHTTPLogger.notice("token refresh cancelled — credentials were cleared in flight")
      return (data, resp)
    } catch {
      cloudHTTPLogger.error("token refresh failed: \(error.localizedDescription, privacy: .public)")
      throw AuthenticationError.temporarilyUnavailable
    }
    return try await exchange(request, attempt: 2) {
      try await urlSession.upload(for: inject($0, tokens: fresh), fromFile: fileURL)
    }
  }

  // MARK: - Logging helpers

  /// URL paths and query parameters can carry user data (filenames, ids).
  /// We log them at `.public` because debugging a multi-tenant cloud
  /// without seeing the actual URL is impractical. Bodies are NOT logged
  /// (could contain tokens) except for the response body's first 512
  /// bytes, which is enough to diagnose decode failures and short error
  /// payloads but truncates auth responses before tokens leak.
  private static func logRequest(_ req: URLRequest, attempt: Int) {
    let method = req.httpMethod ?? "GET"
    let url = req.url?.absoluteString ?? "<no-url>"
    let attemptNote = attempt > 1 ? " (retry #\(attempt))" : ""
    cloudHTTPLogger.debug(
      "→ \(method, privacy: .public) \(url, privacy: .public)\(attemptNote, privacy: .public)")
  }

  private static func logResponse(_ resp: URLResponse, data: Data, request req: URLRequest) {
    let url = req.url?.absoluteString ?? "<no-url>"
    let status = (resp as? HTTPURLResponse)?.statusCode ?? -1
    let bytes = data.count
    cloudHTTPLogger.debug(
      "← \(status, privacy: .public) \(bytes, privacy: .public)B  \(url, privacy: .public)")

    // Log the body preview ONLY for 4xx/5xx (error payloads, usually JSON
    // error messages) and for plausibly-textual successful responses
    // small enough to be a JSON document, not a thumbnail. Skips
    // /api/auth/* responses entirely so access/refresh tokens never reach
    // the log.
    let isAuthEndpoint = url.contains("/api/auth/")
    let isError = !(200..<300).contains(status)
    let isSmallText = bytes > 0 && bytes < 8192
    let contentType =
      (resp as? HTTPURLResponse)?
      .value(forHTTPHeaderField: "Content-Type") ?? ""
    let looksTextual =
      contentType.contains("json")
      || contentType.contains("text")
      || contentType.isEmpty

    if !isAuthEndpoint && (isError || (isSmallText && looksTextual)) {
      let preview = String(data: data.prefix(512), encoding: .utf8) ?? "<non-utf8 \(bytes)B>"
      cloudHTTPLogger.debug("← body: \(preview, privacy: .public)")
    }
  }
}
