import CoreTransferable
import MapleLibrary
import SwiftUI

/// Prefer internal selection identity when an outgoing drag also carries file URLs.
/// A single destination keeps a sidebar move from turning into a folder-open (#4632).
enum AssetOrFileDrop: Transferable {
  case selection(DraggedAssetPayload)
  case file(URL)

  static var transferRepresentation: some TransferRepresentation {
    ProxyRepresentation(importing: { (payload: DraggedAssetPayload) in Self.selection(payload) })
    ProxyRepresentation(importing: { (url: URL) in Self.file(url) })
  }

  static func assetIDs(in items: [Self]) -> Set<AssetRef.ID> {
    Set(
      items.flatMap { item in
        if case .selection(let payload) = item { return payload.ids }
        return []
      })
  }

  /// Hands a drop to one handler and answers whether it was taken. Photos
  /// dragged from the grid win: Maple's grid drag also carries each photo's
  /// file URL, and those are the same photos, so they are not offered to
  /// `files` too, not even when `assets` turns the photos down.
  static func accept(
    _ items: [Self], assets: (Set<AssetRef.ID>) -> Bool, files: ([URL]) -> Bool
  ) -> Bool {
    let ids = assetIDs(in: items)
    if !ids.isEmpty { return assets(ids) }
    let urls = items.compactMap { item -> URL? in
      if case .file(let url) = item { return url }
      return nil
    }
    return !urls.isEmpty && files(urls)
  }
}

extension View {
  /// Makes a row of the sources tree a drop target the way Maple's own
  /// folder rows are: photos dragged from the grid arrive as their ids,
  /// files dragged from outside as URLs. Each handler answers whether it
  /// took the drop; a `false` tells the system the drop failed. A
  /// single-expression `assets` closure returning `Bool` uses that value
  /// as the accept or decline decision. Decide synchronously before
  /// returning and only start work for a drop you accept.
  ///
  /// A drag from Maple's grid carries both the photos' ids and their file
  /// URLs. The ids go to `assets` and the URLs are dropped, as on Maple's own
  /// folder rows, even when `assets` declines.
  public func assetOrFileDropDestination(
    isTargeted: @escaping (Bool) -> Void,
    assets: @escaping (Set<AssetRef.ID>) -> Bool,
    files: @escaping ([URL]) -> Bool
  ) -> some View {
    dropDestination(
      for: AssetOrFileDrop.self,
      action: { (items: [AssetOrFileDrop], _: CGPoint) -> Bool in
        AssetOrFileDrop.accept(items, assets: assets, files: files)
      }, isTargeted: isTargeted)
  }

  /// The same drop target for an `assets` handler that always takes the
  /// photos, as Maple's own folder rows do.
  @_disfavoredOverload
  public func assetOrFileDropDestination(
    isTargeted: @escaping (Bool) -> Void,
    assets: @escaping (Set<AssetRef.ID>) -> Void,
    files: @escaping ([URL]) -> Bool
  ) -> some View {
    assetOrFileDropDestination(
      isTargeted: isTargeted,
      assets: { (ids: Set<AssetRef.ID>) -> Bool in
        assets(ids)
        return true
      }, files: files)
  }
}
