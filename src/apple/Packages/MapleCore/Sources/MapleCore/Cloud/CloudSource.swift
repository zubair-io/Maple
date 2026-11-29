// CloudSource.swift
//
// `ImageSource` that talks to a Maple Cloud server, scoped to one
// registered library (folder). Lists files via `/api/folder/:slug/*` —
// enriched with media entries, size/ext/mtime and EXIF — so the user sees
// subdirectory structure and the listing keeps up with the filesystem
// instead of waiting for the indexer.
//
// `ImageRef.id` is `fs:<absPath>` (same convention as the web's editor
// identifiers). Thumbnails and previews go through the unified
// `/api/thumb|preview/:slug/*` routes (#1325), the absolute path
// translated to a `slug:relPath` address by `CloudAddressResolver`.
// Original bytes use `/api/image/:slug/*`, whose replica resolver preserves
// mirror failover when the primary volume is unavailable (#3999 / #4002).
//
// CloudSidecarStore routes these fs: identifiers through the path-keyed
// XMP endpoint, so edits do not depend on the indexer catching up (#3357).

import Foundation
import MapleCloudKit
import os

public actor CloudSource {
  /// The URL requests actually go to — the local-network-resolved
  /// effective URL when a LAN mapping is active.
  public let server: URL
  /// Canonical registry-key URL the auth session and `CatalogRef.serverID`
  /// are keyed on. Equal to `server` unless the caller resolved a LAN
  /// mapping first; carried so refs built from a listing never leak the
  /// effective URL into identity-keyed consumers (#4712).
  public let identity: URL
  public let folderID: String
  public let libraryPath: String
  /// Absolute path being browsed at the moment. Defaults to the
  /// library root; bumped by `navigate(to:)` for subfolder drill-down.
  public private(set) var currentPath: String
  private let httpClient: AuthenticatedHTTPClient
  /// Absolute path → `slug:relPath` for unified folder/original/thumb/preview routes.
  /// Root-matched against `/api/folders` rather than derived from
  /// `folderID`/`libraryPath`, because the timeline builds one `CloudSource`
  /// per SERVER (`libraryPath: ""`) and serves assets from every library on
  /// it through that one instance.
  private let addresses: CloudAddressResolver
  /// Absolute path → the latest listing's `thumbVersion`, sent as `?v=` so
  /// the server and the edge answer the thumb `immutable` (#6013).
  private let thumbVersions = OSAllocatedUnfairLock<[String: String]>(initialState: [:])

  public init(
    server: URL,
    identity: URL? = nil,
    folderID: String,
    libraryPath: String,
    httpClient: AuthenticatedHTTPClient
  ) {
    self.server = server
    self.identity = identity ?? server
    self.folderID = folderID
    self.libraryPath = libraryPath
    self.currentPath = libraryPath
    self.httpClient = httpClient
    self.addresses = CloudAddressResolver(server: server, httpClient: httpClient)
  }

  /// Drill into a subfolder. The next `images()` call lists its contents.
  public func navigate(to absPath: String) {
    currentPath = absPath
  }

  // MARK: - URL helpers

  func url(_ path: String, query: [URLQueryItem] = []) -> URL {
    var c = URLComponents(url: server.appending(path: path), resolvingAgainstBaseURL: false)!
    if !query.isEmpty { c.queryItems = query }
    return c.url!
  }

  /// Strip the `fs:` prefix to recover the absolute path. Returns the
  /// input unchanged if no prefix is present (defensive).
  static func absPath(from refID: String) -> String {
    refID.hasPrefix("fs:") ? String(refID.dropFirst(3)) : refID
  }
}

extension CloudSource: ImageSource {
  public nonisolated var thumbnailsAreLatencyBound: Bool { true }

  public nonisolated func thumbToken(for ref: ImageRef) -> String? {
    thumbVersions.withLock { $0[Self.absPath(from: ref.id)] }
  }

  /// Returns the IMMEDIATE image children of `currentPath`. Subfolders
  /// are not included in the returned list — they're surfaced via the
  /// listing's `dirs` separately. Single round-trip; no auto-pagination.
  public func images() async throws -> [ImageRef] {
    let listing = try await listDir(absPath: currentPath)
    // #959: was a fresh `ISO8601DateFormatter()` per call; the shared,
    // cached `ISO8601FlexibleDateDecoding` parser also tolerates the
    // fractional-second form the server emits, which the previous
    // plain-only formatter would have silently failed to parse.
    return listing.images.map { img in
      let captureDate = img.exif?.capturedAt.flatMap { ISO8601FlexibleDateDecoding.date(from: $0) }
      return ImageRef(
        id: "fs:\(img.path)", displayName: img.name, url: nil,
        captureDate: captureDate)
    }
  }

  /// Full directory listing — used by callers that also want subfolders
  /// (sidebar drill-down, breadcrumb navigation). `stackRawJpeg` sends
  /// `stack=1`, asking the server to fold each RAW+JPEG pair into the RAW's
  /// entry (#5050); only stack-aware callers pass it, so everything else
  /// keeps seeing both files.
  public func listDir(absPath: String, stackRawJpeg: Bool = false) async throws -> FsDirListing {
    let folderURL = try await addresses.url(route: "folder", absPath: absPath)
    let dirURL =
      stackRawJpeg
      ? folderURL.appending(queryItems: [URLQueryItem(name: "stack", value: "1")]) : folderURL
    let req = URLRequest(url: dirURL)
    let (data, resp) = try await httpClient.data(for: req)
    try Self.checkOK(resp, data: data)
    do {
      let listing = try JSONDecoder().decode(FsDirListing.self, from: data)
      recordThumbVersions(of: listing)
      return listing
    } catch {
      let preview = String(data: data.prefix(2048), encoding: .utf8) ?? "<non-utf8 \(data.count)B>"
      cloudHTTPLogger.error(
        "decode FsDirListing failed (path \(absPath, privacy: .public)): \(error.localizedDescription, privacy: .public) — body preview: \(preview, privacy: .public)"
      )
      throw error
    }
  }

  /// The user's 'Show one image for RAW+JPEG pairs' preference for this server
  /// (`stack_raw_jpeg` on `/api/display/config`, #5050), read once and then
  /// kept by `ServerRawJpegStackPreference`.
  public func stacksRawJpegPairs() async -> Bool {
    await ServerRawJpegStackPreference.reader(
      identity: identity, server: server, httpClient: httpClient)()
  }

  /// Grid thumbnail via `GET /api/thumb/:slug/*` — one fixed tier per
  /// asset (#2220), content-keyed ETag, generated on demand for files the
  /// indexer has not reached yet. nil on 404; a 202 or 5xx throws an
  /// error ``isServerNotReady(_:)`` recognises, so the cell asks again
  /// instead of downloading the original.
  public func thumb(for ref: ImageRef) async throws -> Data? {
    let abs = Self.absPath(from: ref.id)
    let thumbURL = try await addresses.url(route: "thumb", absPath: abs)
    let versioned = thumbToken(for: ref).map {
      thumbURL.appending(queryItems: [URLQueryItem(name: "v", value: $0)])
    }
    let (data, resp) = try await httpClient.dataWithoutResponseCache(
      for: URLRequest(url: versioned ?? thumbURL))
    switch (resp as? HTTPURLResponse)?.statusCode {
    case 404: return nil
    case 202: throw NSError(domain: Self.errorDomain, code: 202)
    default:
      try Self.checkOK(resp, data: data)
      return data
    }
  }

  static let errorDomain = "CloudSource"

  /// A server that answered it cannot serve the thumbnail yet — busy,
  /// starting up, or behind an edge timeout such as Cloudflare's 524 —
  /// rather than that it has none.
  public nonisolated static func isServerNotReady(_ error: any Error) -> Bool {
    let status = error as NSError
    return status.domain == errorDomain && (status.code == 202 || (500..<600).contains(status.code))
  }

  /// One source serves a whole server, so the map is emptied once it holds
  /// this many paths. A dropped path asks for its thumb unversioned (the
  /// server revalidates it) until its folder is listed again.
  static let thumbVersionLimit = 20_000

  private func recordThumbVersions(of listing: FsDirListing) {
    thumbVersions.withLock { versions in
      if versions.count + listing.images.count > Self.thumbVersionLimit {
        versions.removeAll(keepingCapacity: true)
      }
      for image in listing.images {
        versions[image.path] = image.thumbVersion
      }
    }
  }

  /// Display-resolution (1280 px long-edge) preview via
  /// `GET /api/preview/:slug/*` — the server generates it on demand into the
  /// folder's `.maple/previews/` (shared with the indexer's preview stage
  /// artifact) and caches it there. nil on 404, and on the route's 202
  /// "indexing" reply for a file that has no catalog row yet, so the
  /// Preview screen keeps showing the thumbnail in both cases. Callers that
  /// retry use ``previewOutcome(for:)`` instead.
  public func preview(for ref: ImageRef) async throws -> Data? {
    let previewURL = try await addresses.url(route: "preview", absPath: Self.absPath(from: ref.id))
    return try await getOrNilWhenUnavailable(previewURL)
  }

  /// The display tier, classified (#5432): bytes, indexing with the
  /// server's `Retry-After`, not found, or a transient failure.
  public func previewOutcome(for ref: ImageRef) async -> PreviewFetchOutcome {
    let started = ContinuousClock.now
    let outcome: PreviewFetchOutcome
    do {
      let previewURL = try await addresses.url(
        route: "preview", absPath: Self.absPath(from: ref.id))
      let (data, response) = try await httpClient.data(for: URLRequest(url: previewURL))
      outcome = PreviewFetchOutcome.classify(data: data, response: response)
    } catch {
      outcome = PreviewFetchOutcome.classify(error: error)
    }
    PreviewLoadLog.record(
      stage: .fetch, event: outcome.data == nil ? .fail : .finish, assetID: ref.id,
      sourceKind: "cloud", bytes: outcome.data?.count,
      elapsedMs: PreviewLoadLog.milliseconds(since: started), reason: outcome.reason)
    return outcome
  }

  /// Original bytes via `/api/image/:slug/*`, with server-side mirror
  /// failover and the same cached address mapping as thumbnails/previews.
  public func rawBytes(for ref: ImageRef) async throws -> Data {
    let abs = Self.absPath(from: ref.id)
    let rawURL = try await addresses.url(route: "image", absPath: abs)
    let req = URLRequest(url: rawURL)
    let (data, resp) = try await httpClient.data(for: req)
    try Self.checkOK(resp, data: data)
    return data
  }

  /// Disk-backed original delivery for file promises; every auth attempt
  /// owns and cleans its download, including a rejected 401 response.
  public func writeOriginal(
    for ref: ImageRef, to destination: URL,
    onProgress: @escaping AssetRef.OriginalFileProgress = { _, _ in }
  ) async throws {
    let rawURL = try await addresses.url(route: "image", absPath: Self.absPath(from: ref.id))
    let (_, response) = try await httpClient.refreshIfNeededAndRetry(
      request: Self.uncompressed(URLRequest(url: rawURL))
    ) { request in
      let download = DownloadProgressDelegate(fallbackTotal: nil, onProgress: onProgress)
      let (temporary, response) = try await download.download(for: request)
      defer { try? FileManager.default.removeItem(at: temporary) }
      if let http = response as? HTTPURLResponse, (200..<300).contains(http.statusCode) {
        try Task.checkCancellation()
        try FileManager.default.copyItem(at: temporary, to: destination)
      }
      return ((), response)
    }
    try Self.checkOK(response, data: Data())
  }

  /// From the headers of a one-byte range request (#5489); the body is
  /// never read, so a proxy that ignores `Range` costs nothing.
  public func originalSize(for ref: ImageRef) async throws -> Int64? {
    var request = Self.uncompressed(
      URLRequest(
        url: try await addresses.url(route: "image", absPath: Self.absPath(from: ref.id))))
    request.setValue("bytes=0-0", forHTTPHeaderField: "Range")
    let (_, response) = try await httpClient.refreshIfNeededAndRetry(request: request) {
      ((), try await Self.headers(for: $0))
    }
    try Self.checkOK(response, data: Data())
    return Self.totalBytes(of: response)
  }

  /// A compressed transfer's length isn't the file's, and the size check
  /// after a download compares the two.
  static func uncompressed(_ request: URLRequest) -> URLRequest {
    var request = request
    request.setValue("identity", forHTTPHeaderField: "Accept-Encoding")
    return request
  }

  /// Cancelled as soon as the headers arrive.
  static func headers(
    for request: URLRequest, protocolClasses: [AnyClass]? = nil
  ) async throws -> URLResponse {
    let configuration = URLSessionConfiguration.ephemeral
    configuration.urlCache = nil
    configuration.httpCookieStorage = nil
    configuration.urlCredentialStorage = nil
    if let protocolClasses { configuration.protocolClasses = protocolClasses }
    let session = URLSession(configuration: configuration)
    defer { session.invalidateAndCancel() }
    let (body, response) = try await session.bytes(for: request)
    body.task.cancel()
    return response
  }

  static func totalBytes(of response: URLResponse) -> Int64? {
    guard let http = response as? HTTPURLResponse else { return nil }
    guard http.statusCode == 206 else {
      return http.expectedContentLength >= 0 ? http.expectedContentLength : nil
    }
    return totalBytes(contentRange: http.value(forHTTPHeaderField: "Content-Range"))
  }

  static func totalBytes(contentRange: String?) -> Int64? {
    contentRange?.split(separator: "/").last.flatMap { Int64($0) }
  }

  /// Seekable streaming URL for AVPlayer. The endpoint self-authenticates via
  /// query token because AVPlayer cannot attach the bearer header.
  public func videoURL(for refID: String) async throws -> URL {
    let abs = Self.absPath(from: refID)
    let token = try await httpClient.accessTokenForURL()
    return httpClient.routedURL(
      url(
        "/api/video/fs",
        query: [
          URLQueryItem(name: "path", value: abs),
          URLQueryItem(name: "token", value: token),
        ]))
  }

  /// The clip an Android Motion Photo embeds in this still, as a seekable
  /// AVPlayer URL, or nil when the server has none (#5447). The HEAD probe
  /// lets Full image decide whether to offer playback without fetching it;
  /// the URL carries a short-lived token, so mint it again at play time.
  public func motionClipURL(for refID: String) async throws -> URL? {
    let address = try await addresses.url(route: "motion", absPath: Self.absPath(from: refID))
    let token = try await httpClient.accessTokenForURL()
    let clipURL = address.appending(queryItems: [URLQueryItem(name: "token", value: token)])
    var probe = URLRequest(url: clipURL)
    probe.httpMethod = "HEAD"
    let (_, response) = try await httpClient.data(for: probe)
    return (response as? HTTPURLResponse)?.statusCode == 200 ? httpClient.routedURL(clipURL) : nil
  }

  /// Download the full RAW bytes for `ref` while reporting byte-level
  /// progress (#822). Routes through a delegate-backed download task
  /// configured with a `DownloadProgressDelegate` — the non-buffered transport
  /// the auth client's `refreshIfNeededAndRetry` helper was built for (it
  /// streams to a temp file instead of holding the whole response in memory)
  /// — and that delegate forwards `totalBytesWritten` /
  /// `totalBytesExpectedToWrite` to `onProgress`.
  ///
  /// `expectedTotal` is the caller's best-known size (the catalog
  /// `SearchAsset.size`), used to seed the progress total before the
  /// response headers arrive and as a fallback when the server omits a
  /// `Content-Length` (the delegate reports `-1` then). Once headers land,
  /// the delegate's `totalBytesExpectedToWrite` supersedes it.
  ///
  /// `onProgress` is `@Sendable` and is invoked off the actor (from the
  /// `URLSession` delegate queue); the caller is responsible for hopping to
  /// whatever actor the progress sink lives on and for throttling. The
  /// returned `Data` is the fully-downloaded file, matching `rawBytes`.
  public func rawBytesWithProgress(
    for ref: ImageRef,
    expectedTotal: Int64?,
    onProgress: @escaping @Sendable (_ received: Int64, _ total: Int64?) -> Void
  ) async throws -> Data {
    let abs = Self.absPath(from: ref.id)
    let rawURL = try await addresses.url(route: "image", absPath: abs)
    let req = URLRequest(url: rawURL)

    let (data, resp) = try await httpClient.refreshIfNeededAndRetry(request: req) { injected in
      let delegate = DownloadProgressDelegate(fallbackTotal: expectedTotal, onProgress: onProgress)
      let (fileURL, response) = try await delegate.download(for: injected)
      // Consume and remove each attempt's owned temp before auth decides
      // whether to retry a 401, so neither successful nor failed attempts leak.
      defer { try? FileManager.default.removeItem(at: fileURL) }
      return (try Data(contentsOf: fileURL), response)
    }

    try Self.checkOK(resp, data: data)
    return data
  }

  public func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {
    // Editing uses CloudSidecarStore for full adjustment serialization,
    // passthrough preservation, and debounce. This protocol's metadata-only
    // Sidecar value cannot represent that edit transaction.
    throw NSError(
      domain: "CloudSource", code: -1,
      userInfo: [
        NSLocalizedDescriptionKey: "Use CloudSidecarStore for cloud XMP writes."
      ])
    _ = sidecar
  }

  /// Free-text search against `GET /api/search`, scoped to this source's
  /// library. The richer filter UI drives `CloudSearchClient` directly via
  /// `SearchViewModel`; this protocol entry point covers the minimal
  /// `q`/limit/offset envelope so generic `ImageSource` callers can search
  /// a cloud library without knowing the full param surface.
  public func search(_ query: SearchQuery) async throws -> [ImageRef]? {
    var params = SearchParams(libraryID: folderID)
    params.q = query.q
    let client = CloudSearchClient(server: server, httpClient: httpClient)
    let limit = max(1, query.limit ?? 100)
    let offset = max(0, query.offset ?? 0)

    // The server paginates by page, not offset. Fetch the page(s) spanning
    // [offset, offset + limit) and slice, so a non-aligned offset (e.g. 50
    // with limit 100) returns that exact window instead of silently
    // snapping to the page boundary.
    let dropFront = offset % limit
    var collected: [SearchAsset] = []
    var page = offset / limit
    while collected.count < dropFront + limit {
      let resp = try await client.search(params, page: page, limit: limit)
      collected.append(contentsOf: resp.results)
      if resp.results.count < limit { break }  // reached the last page
      page += 1
    }
    let window = collected.dropFirst(dropFront).prefix(limit)

    // #959: see the same fix in `images()` above.
    return window.map { a in
      ImageRef(
        id: a.id, displayName: a.filename, url: nil,
        captureDate: a.captured_at.flatMap { ISO8601FlexibleDateDecoding.date(from: $0) })
    }
  }

  // MARK: - Helpers

  /// nil on 404 (nothing to show) and on 202 (the unified preview route's
  /// "indexing, retry shortly" JSON reply — not pixels); every other
  /// non-2xx throws.
  private func getOrNilWhenUnavailable(_ url: URL, keepingHTTPCopy: Bool = true) async throws
    -> Data?
  {
    let req = URLRequest(url: url)
    let (data, resp) =
      keepingHTTPCopy
      ? try await httpClient.data(for: req)
      : try await httpClient.dataWithoutResponseCache(for: req)
    if let http = resp as? HTTPURLResponse, http.statusCode == 404 || http.statusCode == 202 {
      return nil
    }
    try Self.checkOK(resp, data: data)
    return data
  }

  static func checkOK(_ resp: URLResponse, data: Data) throws {
    guard let http = resp as? HTTPURLResponse, (200..<300).contains(http.statusCode) else {
      let body = String(data: data, encoding: .utf8) ?? ""
      throw NSError(
        domain: errorDomain,
        code: (resp as? HTTPURLResponse)?.statusCode ?? -1,
        userInfo: [NSLocalizedDescriptionKey: body])
    }
  }
}
