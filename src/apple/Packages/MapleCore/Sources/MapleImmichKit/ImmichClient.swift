import Foundation

#if canImport(FoundationNetworking)
  import FoundationNetworking
#endif

/// One Immich server reached with one API key. Stateless over HTTP, so any
/// number of these may exist for the same server.
public actor ImmichClient {
  /// What Maple needs to browse and edit. Upload and stacking are checked
  /// separately when the user sends a photo back.
  public static let browsePermissions = [
    "asset.read", "asset.view", "asset.download", "asset.update", "album.read",
  ]
  public static let sendBackPermissions = ["asset.upload", "stack.create", "albumAsset.create"]

  public let baseURL: URL
  private let apiKey: String
  private let session: URLSession

  public init(baseURL: URL, apiKey: String, session: URLSession = .shared) {
    self.baseURL = baseURL
    self.apiKey = apiKey
    self.session = session
  }

  /// Accepts what people paste: a bare host, a trailing slash, or the `/api` suffix.
  public static func normalizedBaseURL(_ text: String) throws -> URL {
    let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
    let withScheme = trimmed.contains("://") ? trimmed : "https://\(trimmed)"
    guard var components = URLComponents(string: withScheme),
      let scheme = components.scheme?.lowercased(), scheme == "https" || scheme == "http",
      let host = components.host, !host.isEmpty
    else { throw ImmichError.invalidServerURL(text) }
    let path = components.path.hasSuffix("/") ? String(components.path.dropLast()) : components.path
    components.path = path.hasSuffix("/api") ? String(path.dropLast(4)) : path
    components.query = nil
    components.fragment = nil
    guard let url = components.url else { throw ImmichError.invalidServerURL(text) }
    return url
  }

  // MARK: - Server and key

  public func serverVersion() async throws -> ImmichServerVersion {
    try await json(request(path: "server/version", authenticated: false))
  }

  public func currentKey() async throws -> ImmichAPIKey {
    try await json(request(path: "api-keys/me"))
  }

  /// Fails with a message a person can act on: wrong address, old server, bad key, or missing scopes.
  public func validate() async throws -> ImmichAPIKey {
    let version = try await serverVersion()
    guard version.isSupported else { throw ImmichError.unsupportedVersion(version) }
    let key = try await currentKey()
    let missing = key.missing(Self.browsePermissions)
    guard missing.isEmpty else { throw ImmichError.missingPermissions(missing) }
    return key
  }

  // MARK: - Browsing

  public func albums() async throws -> [ImmichAlbum] {
    try await json(request(path: "albums"))
  }

  /// Photos newest first. `page` starts at 1; the page's `nextPage` is nil on the last one.
  public func photos(albumID: String?, page: Int, size: Int = 1000) async throws -> ImmichAssetPage {
    let body = ImmichPhotoQuery(albumIds: albumID.map { [$0] }, page: page, size: size)
    let response: ImmichSearchResponse = try await json(
      request(path: "search/metadata", method: "POST", json: body))
    return response.assets
  }

  public func searchPhotos(fileName: String, size: Int = 250) async throws -> [ImmichAsset] {
    let body = ImmichPhotoQuery(originalFileName: fileName, page: 1, size: size)
    let response: ImmichSearchResponse = try await json(
      request(path: "search/metadata", method: "POST", json: body))
    return response.assets.items
  }

  public func asset(id: String) async throws -> ImmichAsset {
    try await json(request(path: "assets/\(id)"))
  }

  public func thumbnail(id: String, size: ImmichThumbnailSize) async throws -> Data {
    try await data(request(path: "assets/\(id)/thumbnail", query: [URLQueryItem(name: "size", value: size.rawValue)]))
  }

  /// Streams the original to `destination`, replacing anything there.
  public func downloadOriginal(
    id: String, to destination: URL,
    progress: @escaping @Sendable (_ received: Int64, _ total: Int64?) -> Void = { _, _ in }
  ) async throws {
    let observer = ImmichDownloadProgress(report: progress)
    let (temporary, response) = try await session.download(
      for: request(path: "assets/\(id)/original"), delegate: observer)
    try check(response, body: nil)
    let manager = FileManager.default
    try manager.createDirectory(
      at: destination.deletingLastPathComponent(), withIntermediateDirectories: true)
    if manager.fileExists(atPath: destination.path) { try manager.removeItem(at: destination) }
    try manager.moveItem(at: temporary, to: destination)
  }

  // MARK: - Edits and rating

  public func metadata(assetID: String) async throws -> [ImmichMetadataEntry] {
    try await json(request(path: "assets/\(assetID)/metadata"))
  }

  public func setMetadata(assetID: String, key: String, value: [String: String]) async throws {
    let body = ImmichMetadataUpsert(items: [.init(key: key, value: value)])
    _ = try await data(request(path: "assets/\(assetID)/metadata", method: "PUT", json: body))
  }

  /// `nil` clears the rating; -1 is Immich's reject.
  public func setRating(assetID: String, rating: Int?) async throws {
    _ = try await data(
      request(path: "assets/\(assetID)", method: "PUT", json: ImmichRatingUpdate(rating: rating)))
  }

  // MARK: - Sending back

  public func uploadJPEG(
    fileURL: URL, fileName: String, createdAt: Date, sidecar: Data?
  ) async throws -> ImmichUploadResult {
    let fileModifiedAt =
      (try? fileURL.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate)
      ?? createdAt
    let form = ImmichMultipartForm()
      .field("fileCreatedAt", ImmichDate.format(createdAt))
      .field("fileModifiedAt", ImmichDate.format(fileModifiedAt))
      .field("filename", fileName)
      .file("assetData", fileName: fileName, mimeType: "image/jpeg", data: try Data(contentsOf: fileURL))
    let withSidecar = sidecar.map {
      form.file("sidecarData", fileName: fileName + ".xmp", mimeType: "application/xml", data: $0)
    } ?? form
    var upload = try request(path: "assets", method: "POST")
    upload.setValue(withSidecar.contentType, forHTTPHeaderField: "Content-Type")
    upload.httpBody = withSidecar.body
    return try await json(upload)
  }

  /// The first id becomes the stack's cover.
  public func stack(assetIDs: [String]) async throws -> String {
    let created: ImmichStackResponse = try await json(
      request(path: "stacks", method: "POST", json: ["assetIds": assetIDs]))
    return created.id
  }

  public func albums(containing assetID: String) async throws -> [ImmichAlbum] {
    try await json(request(path: "albums", query: [URLQueryItem(name: "assetId", value: assetID)]))
  }

  public func add(assetIDs: [String], toAlbum albumID: String) async throws {
    _ = try await data(request(path: "albums/\(albumID)/assets", method: "PUT", json: ["ids": assetIDs]))
  }

  // MARK: - Transport

  private func request(
    path: String, method: String = "GET", query: [URLQueryItem] = [], authenticated: Bool = true
  ) throws -> URLRequest {
    var components = URLComponents(
      url: baseURL.appendingPathComponent("api/" + path), resolvingAgainstBaseURL: false)
    components?.queryItems = query.isEmpty ? nil : query
    guard let url = components?.url else { throw ImmichError.invalidServerURL(baseURL.absoluteString) }
    var request = URLRequest(url: url)
    request.httpMethod = method
    request.setValue("application/json", forHTTPHeaderField: "Accept")
    if authenticated { request.setValue(apiKey, forHTTPHeaderField: "x-api-key") }
    return request
  }

  private func request<Body: Encodable>(path: String, method: String, json body: Body) throws -> URLRequest {
    var request = try request(path: path, method: method)
    request.setValue("application/json", forHTTPHeaderField: "Content-Type")
    request.httpBody = try JSONEncoder().encode(body)
    return request
  }

  private func data(_ request: URLRequest) async throws -> Data {
    let (body, response) = try await session.data(for: request)
    try check(response, body: body)
    return body
  }

  private func json<Value: Decodable>(_ request: URLRequest) async throws -> Value {
    try JSONDecoder().decode(Value.self, from: try await data(request))
  }

  private func check(_ response: URLResponse, body: Data?) throws {
    guard let http = response as? HTTPURLResponse else { return }
    switch http.statusCode {
    case 200..<300: return
    case 401: throw ImmichError.unauthorized
    default:
      let message = body.flatMap { try? JSONDecoder().decode(ImmichErrorBody.self, from: $0) }?.message
      throw ImmichError.http(status: http.statusCode, message: message)
    }
  }
}

private struct ImmichErrorBody: Decodable {
  let message: String?
}

/// Uses the flat search fields every v3 server accepts; v3.2 deprecated them
/// in favour of `filter` but still honours them.
struct ImmichPhotoQuery: Encodable {
  var albumIds: [String]?
  var originalFileName: String?
  var page: Int
  var size: Int
  var type = "IMAGE"
  var visibility = "timeline"
  var withExif = true
  var order = "desc"

  init(albumIds: [String]? = nil, originalFileName: String? = nil, page: Int, size: Int) {
    self.albumIds = albumIds
    self.originalFileName = originalFileName
    self.page = page
    self.size = size
  }
}

private struct ImmichMetadataUpsert: Encodable {
  struct Item: Encodable {
    let key: String
    let value: [String: String]
  }
  let items: [Item]
}

private struct ImmichRatingUpdate: Encodable {
  let rating: Int?

  func encode(to encoder: any Encoder) throws {
    var container = encoder.container(keyedBy: CodingKeys.self)
    try container.encode(rating, forKey: .rating)
  }

  private enum CodingKeys: String, CodingKey { case rating }
}

private final class ImmichDownloadProgress: NSObject, URLSessionDownloadDelegate, @unchecked Sendable {
  private let report: @Sendable (Int64, Int64?) -> Void

  init(report: @escaping @Sendable (Int64, Int64?) -> Void) {
    self.report = report
  }

  func urlSession(
    _ session: URLSession, downloadTask: URLSessionDownloadTask, didWriteData bytesWritten: Int64,
    totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64
  ) {
    report(totalBytesWritten, totalBytesExpectedToWrite > 0 ? totalBytesExpectedToWrite : nil)
  }

  func urlSession(
    _ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL
  ) {}
}
