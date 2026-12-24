import CoreGraphics
import Foundation
import RawPipeline

/// How a folder's grid is ordered, folded and sized (#6699). Kept per folder.
public struct BrowseArrangement: Codable, Equatable, Sendable {
  public enum Sort: String, Codable, CaseIterable, Sendable {
    case captured, name, rating, size, changed
  }

  public enum Grouping: String, Codable, CaseIterable, Sendable {
    case day, camera, nothing
  }

  public enum TileSize: String, Codable, CaseIterable, Sendable {
    case small, medium, large

    /// The size a folder screen starts with (#6791): on a wide one Large, the
    /// nearest to the 5.4 design's 300 pt lines. Large would break the design's
    /// lines on an 11-inch iPad beside its sidebar, so that keeps Medium.
    public static func standard(width: CGFloat) -> TileSize { width >= 1063 ? .large : .medium }

    /// On a phone Small, whose lines are nearest to the 5.4 design's 150 pt.
    public static let phone = TileSize.small

    /// The next size up or down; the end sizes stay as they are.
    public func stepped(larger: Bool) -> TileSize {
      let sizes = Self.allCases
      let next = (sizes.firstIndex(of: self) ?? 0) + (larger ? 1 : -1)
      return sizes.indices.contains(next) ? sizes[next] : self
    }
  }

  /// Tiles, or one row per photo with its facts in columns (#6742).
  public enum Layout: String, Codable, CaseIterable, Sendable {
    case grid, list
  }

  public let sort: Sort
  public let ascending: Bool
  public let grouping: Grouping
  /// Nil until someone picks one: the screen's own `TileSize.standard(width:)`.
  public let size: TileSize?
  public let layout: Layout

  public init(
    sort: Sort = .captured, ascending: Bool = true, grouping: Grouping = .day,
    size: TileSize? = nil, layout: Layout = .grid
  ) {
    self.sort = sort
    self.ascending = ascending
    self.grouping = grouping
    self.size = size
    self.layout = layout
  }

  private enum CodingKeys: String, CodingKey {
    case sort, ascending, grouping, size, layout
  }

  /// Arrangements stored before the List existed read back as grids.
  public init(from decoder: Decoder) throws {
    let stored = try decoder.container(keyedBy: CodingKeys.self)
    self.init(
      sort: try stored.decode(Sort.self, forKey: .sort),
      ascending: try stored.decode(Bool.self, forKey: .ascending),
      grouping: try stored.decode(Grouping.self, forKey: .grouping),
      size: try stored.decodeIfPresent(TileSize.self, forKey: .size),
      layout: try stored.decodeIfPresent(Layout.self, forKey: .layout) ?? .grid)
  }

  public static let standard = BrowseArrangement()

  /// Picking the current sort again turns its direction around.
  public func sorting(by newSort: Sort) -> BrowseArrangement {
    BrowseArrangement(
      sort: newSort, ascending: newSort == sort ? !ascending : true, grouping: grouping,
      size: size, layout: layout)
  }

  public func grouping(by newGrouping: Grouping) -> BrowseArrangement {
    BrowseArrangement(
      sort: sort, ascending: ascending, grouping: newGrouping, size: size, layout: layout)
  }

  public func sized(_ newSize: TileSize) -> BrowseArrangement {
    BrowseArrangement(
      sort: sort, ascending: ascending, grouping: grouping, size: newSize, layout: layout)
  }

  public func laidOut(as newLayout: Layout) -> BrowseArrangement {
    BrowseArrangement(
      sort: sort, ascending: ascending, grouping: grouping, size: size, layout: newLayout)
  }
}

/// One folding run of the grid: a day or a camera and its photos.
public struct BrowseSection: Identifiable, Sendable {
  public let id: String
  public let title: String
  public let detail: String
  public let assets: [AssetRef]
  /// Set when the section is a day.
  public let day: BrowseDayName?
  let picks: Int

  init(
    id: String, title: String, detail: String, assets: [AssetRef], day: BrowseDayName? = nil,
    picks: Int = 0
  ) {
    self.id = id
    self.title = title
    self.detail = detail
    self.assets = assets
    self.day = day
    self.picks = picks
  }

  /// "March · 4 · 1 pick", under the day in the gutter.
  public var gutterDetail: String {
    let counted = [
      day?.month ?? "", "\(assets.count)",
      picks > 0 ? "\(picks) \(picks == 1 ? "pick" : "picks")" : "",
    ]
    return counted.filter { !$0.isEmpty }.joined(separator: " · ")
  }
}

/// A day as the gutter names it: "sat 7" over its month.
public struct BrowseDayName: Equatable, Sendable {
  public let day: String
  public let month: String
}

extension BrowseArrangement {
  /// What the core needs to place one photo.
  struct Facts: Encodable, Equatable {
    let name: String
    let captured: Int64?
    let day: String
    let stars: Int
    let bytes: Int64
    let changed: Int64?
    let camera: String
  }

  struct Placed: Decodable, Equatable {
    struct Group: Decodable, Equatable {
      let key: String
      let start: Int
      let count: Int
    }

    let order: [Int]
    let groups: [Group]
  }

  private struct Request: Encodable {
    let sort: String
    let ascending: Bool
    let group: String
    let photos: [Facts]
  }

  /// Orders and folds photos in the shared core. Nil only on a bug.
  func place(_ photos: [Facts]) -> Placed? {
    let request = Request(
      sort: sort.rawValue, ascending: ascending, group: grouping.rawValue, photos: photos)
    guard let body = try? JSONEncoder().encode(request) else { return nil }
    var out: UnsafeMutablePointer<CChar>?
    let code = body.withUnsafeBytes { bytes in
      maple_browse_arrange(bytes.bindMemory(to: UInt8.self).baseAddress, UInt(bytes.count), &out)
    }
    defer { if let out { maple_free_browse_query_json(out) } }
    guard code == 0, let out else { return nil }
    return try? JSONDecoder().decode(Placed.self, from: Data(String(cString: out).utf8))
  }
}
