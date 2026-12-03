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
}

extension View {
  /// Makes a row of the sources tree a drop target the way Maple's own
  /// folder rows are: photos dragged from the grid arrive as their ids,
  /// files dragged from outside as URLs. `files` answers whether it took
  /// them.
  public func assetOrFileDropDestination(
    isTargeted: @escaping (Bool) -> Void,
    assets: @escaping (Set<AssetRef.ID>) -> Void,
    files: @escaping ([URL]) -> Bool
  ) -> some View {
    dropDestination(
      for: AssetOrFileDrop.self,
      action: { (items: [AssetOrFileDrop], _: CGPoint) -> Bool in
        let ids = AssetOrFileDrop.assetIDs(in: items)
        if !ids.isEmpty {
          assets(ids)
          return true
        }
        let urls = items.compactMap { item -> URL? in
          if case .file(let url) = item { return url }
          return nil
        }
        return !urls.isEmpty && files(urls)
      }, isTargeted: isTargeted)
  }
}
