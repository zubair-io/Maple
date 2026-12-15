import Foundation

public struct DJIPanoramaFolder: Identifiable, Sendable {
  public let storage: Int
  public let path: String
  public let fileDate: Date?
  public var id: String { "\(storage):\(path)" }
  public var name: String { URL(fileURLWithPath: path).lastPathComponent }
}

struct DJIPanoramaSource: Sendable {
  let path: String
  let bytes: Int64
}

public enum DJIImportItem: Identifiable, Sendable {
  case panorama(DJIPanoramaFolder)
  case photo(DJIPhoto, fileDate: Date?)
  public var id: String {
    switch self {
    case .panorama(let folder): return folder.id
    case .photo(let photo, _): return photo.id
    }
  }
  public var name: String {
    switch self {
    case .panorama(let folder): return folder.name
    case .photo(let photo, _): return photo.stem
    }
  }
  public var fileDate: Date? {
    switch self {
    case .panorama(let folder): return folder.fileDate
    case .photo(_, let date): return date
    }
  }
  public var isPanorama: Bool {
    if case .panorama = self { return true }
    return false
  }
}

/// #5877: exhaustive checks within the camera's observed standard naming layout.
/// No USB index, first-gap shortcut, or unverified source count is used.
actor DJIPanoramaLibrary {
  private let http = DJIPanoramaHTTP()
  typealias Progress = @MainActor @Sendable (Int, Int) -> Void

  func folders(storage: Int, progress: @escaping Progress) async throws -> [DJIPanoramaFolder] {
    try await control(storage)
    let cameras = try await scan(
      (0..<1000).map { String(format: "DCIM/DJI_%03d/", $0) }, storage: storage,
      progress: { done, _ in progress(done, 1000) })
    guard !cameras.isEmpty else {
      throw ProbeFailure.message(
        "No standard DJI camera folders were found. Check the Wi-Fi and storage selection. Custom folder names are not supported by this probe."
      )
    }
    let total = 1000 + cameras.count * 10000
    var found: [DJIPanoramaFolder] = []
    for (index, camera) in cameras.enumerated() {
      let prefix = URL(fileURLWithPath: camera.path).lastPathComponent.dropFirst(4)
      let paths = (0..<10000).map { String(format: "DCIM/PANORAMA/%@_%04d/", String(prefix), $0) }
      let base = 1000 + index * 10000
      let groups = try await scan(paths, storage: storage) { done, _ in progress(base + done, total)
      }
      for group in groups {
        try Task.checkCancellation()
        let raw = try await http.head(path: group.path + "PANO_0001.DNG", storage: storage)
        let jpeg =
          raw == nil
          ? try await http.head(path: group.path + "PANO_0001.JPG", storage: storage) : nil
        found.append(
          DJIPanoramaFolder(storage: storage, path: group.path, fileDate: raw?.date ?? jpeg?.date))
      }
    }
    try await control(storage)
    return found.sorted { $0.path > $1.path }
  }

  func sources(in folder: DJIPanoramaFolder, progress: @escaping Progress) async throws
    -> [DJIPanoramaSource]
  {
    try await control(folder.storage)
    guard
      folder.path.range(of: "^DCIM/PANORAMA/[0-9]{3}_[0-9]{4}/$", options: .regularExpression)
        != nil,
      try await http.head(path: folder.path, storage: folder.storage) != nil
    else { throw ProbeFailure.message("The selected panorama folder is no longer available.") }
    let paths = (1..<10000).map { folder.path + String(format: "PANO_%04d.DNG", $0) }
    let entries = try await scan(paths, storage: folder.storage, progress: progress)
    try await control(folder.storage)
    return try entries.sorted { $0.path < $1.path }.map {
      guard let bytes = $0.bytes else { throw ProbeFailure.message("Invalid RAW source metadata.") }
      return DJIPanoramaSource(path: $0.path, bytes: bytes)
    }
  }

  func datedPhotos(_ photos: [DJIPhoto]) async throws -> [DJIImportItem] {
    var items: [DJIImportItem] = []
    for photo in photos {
      try Task.checkCancellation()
      let info = try await http.head(path: photo.path, storage: photo.storage)
      guard let info else {
        throw ProbeFailure.message(
          "A normal original is no longer available. Refresh the photo list.")
      }
      items.append(.photo(photo, fileDate: info.date))
    }
    return items
  }

  private func control(_ storage: Int) async throws {
    guard try await http.head(path: "DCIM/", storage: storage) != nil else {
      throw ProbeFailure.message(
        "No photo storage is reachable. Join the drone's Wi-Fi and check the storage selection.")
    }
  }

  private func scan(_ paths: [String], storage: Int, progress: @escaping Progress) async throws
    -> [DJIPanoramaHTTP.Entry]
  {
    try await withThrowingTaskGroup(of: DJIPanoramaHTTP.Entry?.self) { group in
      var next = 0
      var completed = 0
      var results: [DJIPanoramaHTTP.Entry] = []
      for _ in 0..<min(4, paths.count) {
        let path = paths[next]
        next += 1
        group.addTask { try await self.http.head(path: path, storage: storage) }
      }
      while let result = try await group.next() {
        try Task.checkCancellation()
        if let result { results.append(result) }
        completed += 1
        if completed % 100 == 0 || completed == paths.count {
          await progress(completed, paths.count)
        }
        if next < paths.count {
          let path = paths[next]
          next += 1
          group.addTask { try await self.http.head(path: path, storage: storage) }
        }
      }
      return results
    }
  }
}

actor DJIPanoramaHTTP {
  struct Entry: Sendable {
    let path: String
    let bytes: Int64?
    let date: Date?
  }
  private let redirects = NoRedirects()
  private lazy var session: URLSession = {
    let configuration = URLSessionConfiguration.ephemeral
    configuration.timeoutIntervalForRequest = 5
    configuration.timeoutIntervalForResource = 10
    configuration.httpMaximumConnectionsPerHost = 4
    configuration.urlCache = nil
    return URLSession(configuration: configuration, delegate: redirects, delegateQueue: nil)
  }()

  func head(path: String, storage: Int) async throws -> Entry? {
    var request = URLRequest(url: try Self.url(path: path, storage: storage))
    request.httpMethod = "HEAD"
    for attempt in 0..<2 {
      try Task.checkCancellation()
      do {
        let (_, response) = try await session.data(for: request)
        try Task.checkCancellation()
        guard let response = response as? HTTPURLResponse else {
          throw ProbeFailure.message("The drone returned an invalid file response.")
        }
        return try Self.classify(response, path: path, storage: storage)
      } catch let error as URLError where attempt == 0 && error.code != .cancelled {
        continue
      }
    }
    throw ProbeFailure.message("The drone's Wi-Fi connection was interrupted.")
  }

  static func url(path: String, storage: Int) throws -> URL {
    guard (0...2).contains(storage), path.hasPrefix("DCIM/"), !path.contains("//"),
      path.split(separator: "/").allSatisfy({ $0 != "." && $0 != ".." }),
      path.utf8.allSatisfy({
        (48...57).contains($0) || (65...90).contains($0) || (97...122).contains($0)
          || [0x2f, 0x5f, 0x2d, 0x2e].contains($0)
      })
    else { throw ProbeFailure.message("Invalid drone storage path.") }
    var components = URLComponents(string: "http://192.168.2.1/v2")!
    components.queryItems = [
      URLQueryItem(name: "storage", value: String(storage)), .init(name: "path", value: path),
    ]
    return components.url!
  }

  static func classify(_ response: HTTPURLResponse, path: String, storage: Int) throws -> Entry? {
    if response.statusCode == 404 { return nil }
    if path.hasSuffix("/"), response.statusCode == 301 {
      guard let location = response.value(forHTTPHeaderField: "Location"),
        let redirect = URLComponents(string: location), redirect.scheme == "http",
        redirect.host == "192.168.2.1", redirect.port == nil,
        redirect.user == nil, redirect.password == nil, redirect.path == "/v2/",
        redirect.queryItems?.count == 2,
        redirect.queryItems?.filter({ $0.name == "storage" }).map(\.value) == [String(storage)],
        redirect.queryItems?.filter({ $0.name == "path" }).map(\.value) == [path]
      else { throw ProbeFailure.message("Unrecognized panorama folder response.") }
      return Entry(path: path, bytes: nil, date: nil)
    }
    let mediaType = response.value(forHTTPHeaderField: "Content-Type")?
      .split(separator: ";").first?.trimmingCharacters(in: .whitespaces).lowercased()
    let validType =
      mediaType == "application/octet-stream"
      || (path.hasSuffix(".JPG") && mediaType == "image/jpeg")
    guard !path.hasSuffix("/"), response.statusCode == 200,
      let length = response.value(forHTTPHeaderField: "Content-Length"),
      let bytes = Int64(length), bytes > 0,
      validType
    else {
      throw ProbeFailure.message(
        "The drone interrupted discovery (HTTP \(response.statusCode)). No incomplete list was accepted."
      )
    }
    let formatter = DateFormatter()
    formatter.locale = Locale(identifier: "en_US_POSIX")
    formatter.timeZone = TimeZone(secondsFromGMT: 0)
    formatter.dateFormat = "EEE, dd MMM yyyy HH:mm:ss zzz"
    let date = response.value(forHTTPHeaderField: "Last-Modified").flatMap(formatter.date(from:))
    return Entry(path: path, bytes: bytes, date: date)
  }
}

private final class NoRedirects: NSObject, URLSessionTaskDelegate, @unchecked Sendable {
  func urlSession(
    _ session: URLSession, task: URLSessionTask,
    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
    completionHandler: @escaping (URLRequest?) -> Void
  ) { completionHandler(nil) }
}
