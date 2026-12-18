import Foundation
import MapleEditModel
import MapleFormats
import RawPipeline

/// The Browse filter grammar (#6699), parsed and matched in the shared Rust
/// core (`maple-browse/src/query.rs`) so every app reads a query the same way.
/// A query is one string of `key:value` tokens and words; see that file for
/// the tokens.
public enum BrowseQuery {
  public enum Facet: String, CaseIterable, Sendable {
    case rating, flag, label, kind, edited, camera
  }

  public struct Count: Decodable, Equatable, Sendable {
    public let value: String
    public let count: Int
  }

  public struct Outcome: Decodable, Equatable, Sendable {
    public let matches: [Bool]
    /// The set facets, by key, lowercase.
    public let facets: [String: String]
    public let text: [String]
    /// Each facet's menu values with their counts, `any` first, by key.
    public let counts: [String: [Count]]

    public static let empty = Outcome(matches: [], facets: [:], text: [], counts: [:])

    public var hasCounts: Bool { !counts.isEmpty }

    public func value(of facet: Facet) -> String? { facets[facet.rawValue] }
    public func counts(of facet: Facet) -> [Count] { counts[facet.rawValue] ?? [] }
  }

  /// What the matcher reads about one photo.
  public struct Facts: Encodable, Equatable, Sendable {
    public let name: String
    public let stars: Int
    public let flag: String
    public let label: String?
    public let kind: String
    public let edited: Bool
    public let camera: String
    public let folder: String

    public init(asset: AssetRef, culling: CullingState, edited: Bool, camera: String) {
      name = asset.displayName
      stars = culling.stars
      flag = culling.flag.rawValue
      label = culling.colorLabel?.rawValue
      kind = Self.kind(of: asset)
      self.edited = edited
      self.camera = camera
      folder = asset.primaryURL?.deletingLastPathComponent().lastPathComponent ?? ""
    }

    private static func kind(of asset: AssetRef) -> String {
      let ext = (asset.hintExtension ?? (asset.displayName as NSString).pathExtension)
        .lowercased()
      if asset.stack != nil { return "pair" }
      if asset.isRaw { return "raw" }
      if ext == "heic" || ext == "heif" { return "heic" }
      if ext == "jpg" || ext == "jpeg" { return "jpeg" }
      return "other"
    }
  }

  private struct Request: Encodable {
    let query: String
    let photos: [Facts]
    let counts: Bool
  }

  /// Matches every photo and, with `withCounts`, counts every facet's values.
  /// Nil when the core refuses the request, which only a bug can cause.
  public static func run(_ query: String, over photos: [Facts], withCounts: Bool) -> Outcome? {
    let request = Request(query: query, photos: photos, counts: withCounts)
    guard let body = try? JSONEncoder().encode(request) else {
      return nil
    }
    var out: UnsafeMutablePointer<CChar>?
    let code = body.withUnsafeBytes { bytes in
      maple_browse_query_run(
        bytes.bindMemory(to: UInt8.self).baseAddress, UInt(bytes.count), &out)
    }
    defer { if let out { maple_free_browse_query_json(out) } }
    guard code == 0, let out else { return nil }
    return try? JSONDecoder().decode(Outcome.self, from: Data(String(cString: out).utf8))
  }

  /// `query` with `facet` set to `value`, or cleared when `value` is nil.
  public static func setting(_ facet: Facet, to value: String?, in query: String) -> String {
    var out: UnsafeMutablePointer<CChar>?
    let code = query.withCString { queryPtr in
      facet.rawValue.withCString { keyPtr in
        if let value {
          value.withCString { maple_browse_query_set(queryPtr, keyPtr, $0, &out) }
        } else {
          maple_browse_query_set(queryPtr, keyPtr, nil, &out)
        }
      }
    }
    defer { if let out { maple_free_browse_query_json(out) } }
    guard code == 0, let out else { return query }
    return String(cString: out)
  }
}
