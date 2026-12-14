// ThumbnailWantedSet.swift — the thumbnails the grids have on screen (#6464).
//
// Each grid publishes the photos it currently shows, in reading order. Two
// things read it:
//   - the decode and producer slots (`BoundedAsyncSemaphore` rankers), which
//     hand a free slot to the best-ranked waiting tile rather than the oldest;
//   - `ThumbnailDecoder`'s byte budget, which never evicts a bitmap a grid
//     shows, so scrolling back never finds a blank tile on screen.
// A photo shown by two grids takes its better rank. Work for anything else
// (the filmstrip, the editor's seed) is unranked and keeps arrival order.

import Foundation
import os

public final class ThumbnailWantedSet: Sendable {
  public static let shared = ThumbnailWantedSet()

  public struct Item: Sendable, Hashable {
    /// The grid item id: the prefix of every decoded-bitmap key for the photo.
    public let id: String
    /// The original's path, for a local photo; ranks its thumbnail producer.
    public let path: String?

    public init(id: String, path: String?) {
      self.id = id
      self.path = path
    }
  }

  private struct State {
    var views: [UUID: [Item]] = [:]
    var idRanks: [String: Int] = [:]
    var pathRanks: [String: Int] = [:]

    mutating func rebuild() {
      idRanks = [:]
      pathRanks = [:]
      for items in views.values {
        for (rank, item) in items.enumerated() {
          idRanks[item.id] = min(rank, idRanks[item.id] ?? rank)
          if let path = item.path { pathRanks[path] = min(rank, pathRanks[path] ?? rank) }
        }
      }
    }
  }

  private let state = OSAllocatedUnfairLock(initialState: State())

  public init() {}

  /// Replace what `view` shows; `items` best first.
  public func publish(_ items: [Item], for view: UUID) {
    state.withLock {
      $0.views[view] = items
      $0.rebuild()
    }
    ThumbnailDecoder.trimToBudget()
  }

  public func drop(view: UUID) {
    let dropped = state.withLock { state -> Bool in
      guard state.views.removeValue(forKey: view) != nil else { return false }
      state.rebuild()
      return true
    }
    if dropped { ThumbnailDecoder.trimToBudget() }
  }

  public func rank(forPath path: String) -> Int? {
    state.withLock { $0.pathRanks[path] }
  }

  /// The rank of the photo a decoded-bitmap key belongs to. Keys are the item
  /// id, optionally followed by `:`-separated revision parts, and the camera
  /// seed's key adds a `camera:` prefix; ids may hold `:` themselves, so every
  /// `:` boundary is tried.
  public func rank(forDecodeKey key: String) -> Int? {
    shownMatch(forDecodeKey: key)?.rank
  }

  /// The shown item id a decoded-bitmap key belongs to, if any.
  func shownID(forDecodeKey key: String) -> String? {
    shownMatch(forDecodeKey: key)?.id
  }

  private func shownMatch(forDecodeKey key: String) -> (id: String, rank: Int)? {
    let body = Self.photoPart(of: key)
    return state.withLock { state in
      guard !state.idRanks.isEmpty else { return nil }
      let prefixes = body.indices.filter { body[$0] == ":" }.map { String(body[..<$0]) }
      return ([String(body)] + prefixes)
        .compactMap { id in state.idRanks[id].map { (id: id, rank: $0) } }
        .min { $0.rank < $1.rank }
    }
  }

  /// Whether `key` is a decoded-bitmap key of the photo `id`, at any revision.
  static func decodeKey(_ key: String, belongsTo id: String) -> Bool {
    let body = photoPart(of: key)
    return body == id || body.hasPrefix(id + ":")
  }

  private static func photoPart(of key: String) -> Substring {
    key.hasPrefix(cameraPrefix) ? key.dropFirst(cameraPrefix.count) : key[...]
  }

  public func isShown(decodeKey key: String) -> Bool {
    rank(forDecodeKey: key) != nil
  }

  static let cameraPrefix = "camera:"
}
