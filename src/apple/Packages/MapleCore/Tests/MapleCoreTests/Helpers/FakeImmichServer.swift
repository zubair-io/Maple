// FakeImmichServer.swift — an in-memory Immich v3 server for the Immich tests
// (#6259). Each instance answers on its own random host, so tests can run in
// parallel without sharing a handler.

import Foundation
import os

@testable import MapleCore

final class FakeImmichServer: @unchecked Sendable {
  struct Asset {
    var id: String
    var fileName = "IMG_0001.DNG"
    var checksum = Data("original-checksum".utf8).base64EncodedString()
    var rating: Int?
    var albums: [String] = []
    var original = Data("raw-bytes".utf8)
    var thumbhash: String? = "hash-1"
    var isTrashed = false
    var type = "IMAGE"
  }

  struct Recorded {
    let method: String
    let path: String
    let query: [String: String]
    let apiKey: String?
    let body: Data
  }

  struct State {
    var version = (3, 0, 0)
    var permissions = ["all"]
    var apiKey = "secret"
    var assets: [String: Asset] = [:]
    var albums: [String: String] = [:]
    var metadata: [String: [String: (value: [String: String], updatedAt: Date)]] = [:]
    var stacks: [[String]] = []
    var uploads: [(fileName: String, sidecar: String?)] = []
    var requests: [Recorded] = []
    var offline = false
    var pageSize = 1000
  }

  let baseURL: URL
  private let state = OSAllocatedUnfairLock(initialState: State())

  init() {
    baseURL = URL(string: "https://\(UUID().uuidString.lowercased()).immich.test")!
    FakeImmichProtocol.register(self, host: baseURL.host!)
  }

  deinit { FakeImmichProtocol.unregister(host: baseURL.host!) }

  var session: URLSession {
    let configuration = URLSessionConfiguration.ephemeral
    configuration.protocolClasses = [FakeImmichProtocol.self]
    return URLSession(configuration: configuration)
  }

  func client(apiKey: String = "secret") -> ImmichClient {
    ImmichClient(baseURL: baseURL, apiKey: apiKey, session: session)
  }

  func update(_ change: (inout State) -> Void) { state.withLock(change) }
  func read<T>(_ value: (State) -> T) -> T { state.withLock { value($0) } }

  func requests(_ method: String, _ path: String) -> [Recorded] {
    read { $0.requests.filter { $0.method == method && $0.path == path } }
  }

  func respond(to request: URLRequest, body: Data) -> Result<(Int, Data), URLError> {
    state.withLock { state in
      let url = request.url!
      let path = String(url.path.dropFirst("/api/".count))
      let query = Dictionary(
        (URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems ?? [])
          .map { ($0.name, $0.value ?? "") }, uniquingKeysWith: { _, last in last })
      let apiKey = request.value(forHTTPHeaderField: "x-api-key")
      state.requests.append(
        Recorded(
          method: request.httpMethod ?? "GET", path: path, query: query, apiKey: apiKey,
          body: body))
      guard !state.offline else { return .failure(URLError(.notConnectedToInternet)) }
      if path == "server/version" {
        let (major, minor, patch) = state.version
        return .success((200, json(["major": major, "minor": minor, "patch": patch])))
      }
      guard apiKey == state.apiKey else {
        return .success((401, json(["message": "Invalid API key"])))
      }
      return .success(route(&state, method: request.httpMethod ?? "GET", path: path, query: query, body: body))
    }
  }

  private func route(
    _ state: inout State, method: String, path: String, query: [String: String], body: Data
  ) -> (Int, Data) {
    let parts = path.split(separator: "/").map(String.init)
    let object = (try? JSONSerialization.jsonObject(with: body)) as? [String: Any] ?? [:]
    // The second component of an asset or album path is its id: "assets/:id/metadata".
    let hasID = parts.count > 1 && ["assets", "albums"].contains(parts[0])
    let id = hasID ? parts[1] : ""
    let route = (hasID ? [parts[0], ":id"] + parts.dropFirst(2) : parts).joined(separator: "/")
    switch (method, route) {
    case ("GET", "api-keys/me"):
      return (200, json(["id": "k1", "name": "Maple", "permissions": state.permissions]))
    case ("GET", "albums"):
      let albums = state.albums.sorted { $0.key < $1.key }.filter { id, _ in
        query["assetId"].map { state.assets[$0]?.albums.contains(id) == true } ?? true
      }
      return (200, json(albums.map { ["id": $0.key, "albumName": $0.value, "assetCount": 0] }))
    case ("POST", "search/metadata"):
      let page = object["page"] as? Int ?? 1
      let album = (object["albumIds"] as? [String])?.first
      let name = object["originalFileName"] as? String
      let matching = state.assets.values.sorted { $0.id < $1.id }.filter { asset in
        (album.map { asset.albums.contains($0) } ?? true)
          && (name.map { asset.fileName.contains($0) } ?? true)
      }
      let size = state.pageSize
      let slice = Array(matching.dropFirst((page - 1) * size).prefix(size))
      let hasMore = matching.count > page * size
      return (
        200,
        json([
          "assets": [
            "items": slice.map { assetJSON($0, stacks: state.stacks) },
            "nextPage": hasMore ? String(page + 1) as Any : NSNull(),
          ] as [String: Any]
        ]))
    case ("GET", "assets/:id"):
      guard let asset = state.assets[id] else { return (404, json(["message": "Not found"])) }
      return (200, json(assetJSON(asset, stacks: state.stacks)))
    case ("PUT", "assets/:id"):
      guard state.assets[id] != nil else { return (404, json(["message": "Not found"])) }
      state.assets[id]?.rating = object["rating"] as? Int
      return (200, json(assetJSON(state.assets[id]!, stacks: state.stacks)))
    case ("GET", "assets/:id/thumbnail"):
      return (200, Data("\(query["size"] ?? "")-\(id)".utf8))
    case ("GET", "assets/:id/original"):
      return (200, state.assets[id]?.original ?? Data())
    case ("GET", "assets/:id/metadata"):
      let entries = (state.metadata[id] ?? [:]).map { key, entry in
        ["key": key, "value": entry.value, "updatedAt": ImmichDate.format(entry.updatedAt)]
          as [String: Any]
      }
      return (200, json(entries))
    case ("PUT", "assets/:id/metadata"):
      for item in object["items"] as? [[String: Any]] ?? [] {
        guard let key = item["key"] as? String, let value = item["value"] as? [String: String]
        else { continue }
        state.metadata[id, default: [:]][key] = (value, Date())
      }
      return (200, json([[String: Any]]()))
    case ("POST", "assets"):
      let text = String(decoding: body, as: UTF8.self)
      let fileName = text.components(separatedBy: "name=\"filename\"\r\n\r\n").dropFirst().first?
        .components(separatedBy: "\r\n").first ?? ""
      let id = "upload-\(state.uploads.count + 1)"
      let sidecar = text.components(separatedBy: "name=\"sidecarData\"").dropFirst().first?
        .components(separatedBy: "\r\n\r\n").dropFirst().first?
        .components(separatedBy: "\r\n--").first
      state.uploads.append((fileName, sidecar))
      state.assets[id] = Asset(id: id, fileName: fileName)
      return (201, json(["id": id, "status": "created"]))
    case ("POST", "stacks"):
      // Like Immich: a stack whose primary is listed merges in; listed assets leave any other.
      let listed = object["assetIds"] as? [String] ?? []
      let merged = state.stacks.filter { listed.contains($0[0]) }.flatMap { $0 }
      state.stacks = state.stacks.filter { !listed.contains($0[0]) }
        .map { $0.filter { !listed.contains($0) } }.filter { $0.count > 1 }
      state.stacks.append(listed + merged.filter { !listed.contains($0) })
      return (201, json(["id": "stack-\(state.stacks.count)"]))
    case ("PUT", "albums/:id/assets"):
      for assetID in object["ids"] as? [String] ?? [] { state.assets[assetID]?.albums.append(id) }
      return (200, json([[String: Any]]()))
    default:
      return (404, json(["message": "No route \(method) \(path)"]))
    }
  }

  private func assetJSON(_ asset: Asset, stacks: [[String]]) -> [String: Any] {
    let stack = stacks.firstIndex { $0.contains(asset.id) }.map { index -> [String: Any] in
      [
        "id": "stack-\(index + 1)", "primaryAssetId": stacks[index][0],
        "assetCount": stacks[index].count,
      ]
    }
    return [
      "id": asset.id, "type": asset.type, "originalFileName": asset.fileName,
      "checksum": asset.checksum, "fileCreatedAt": "2026-05-01T10:00:00.000Z",
      "thumbhash": asset.thumbhash.map { $0 as Any } ?? NSNull(), "isFavorite": false, "isTrashed": asset.isTrashed,
      "stack": stack.map { $0 as Any } ?? NSNull(),
      "exifInfo": ["rating": asset.rating.map { $0 as Any } ?? NSNull(), "dateTimeOriginal": "2026-05-01T09:30:00.000Z"],
    ]
  }

  private func json(_ value: Any) -> Data {
    (try? JSONSerialization.data(withJSONObject: value)) ?? Data()
  }
}

final class FakeImmichProtocol: URLProtocol, @unchecked Sendable {
  private static let servers = OSAllocatedUnfairLock<[String: FakeImmichServer]>(initialState: [:])

  static func register(_ server: FakeImmichServer, host: String) {
    servers.withLock { $0[host] = server }
  }

  static func unregister(host: String) {
    _ = servers.withLock { $0.removeValue(forKey: host) }
  }

  override class func canInit(with request: URLRequest) -> Bool { true }
  override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }

  override func startLoading() {
    guard let host = request.url?.host, let server = Self.servers.withLock({ $0[host] }) else {
      client?.urlProtocol(self, didFailWithError: URLError(.cannotFindHost))
      return
    }
    switch server.respond(to: request, body: Self.body(of: request)) {
    case .failure(let error):
      client?.urlProtocol(self, didFailWithError: error)
    case .success(let (status, data)):
      let response = HTTPURLResponse(
        url: request.url!, statusCode: status, httpVersion: "HTTP/1.1",
        headerFields: ["Content-Type": "application/json", "Content-Length": "\(data.count)"])!
      client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
      client?.urlProtocol(self, didLoad: data)
      client?.urlProtocolDidFinishLoading(self)
    }
  }

  override func stopLoading() {}

  private static func body(of request: URLRequest) -> Data {
    if let body = request.httpBody { return body }
    guard let stream = request.httpBodyStream else { return Data() }
    stream.open()
    defer { stream.close() }
    var data = Data()
    var buffer = [UInt8](repeating: 0, count: 64 * 1024)
    while stream.hasBytesAvailable {
      let count = stream.read(&buffer, maxLength: buffer.count)
      guard count > 0 else { break }
      data.append(buffer, count: count)
    }
    return data
  }
}
