// SecondAppFileSheets.swift — Maple's move and trash sheets carrying the
// second app's own folders and trash. The app's shell carries out each
// action; the sheets only hand its own value back.

import MapleLibrary
import MapleLibraryUI
import SwiftUI

/// A folder on the second app's server.
public struct SecondAppServerFolder: Hashable, Sendable {
  public let account: String
  public let path: String

  public init(account: String, path: String) {
    self.account = account
    self.path = path
  }
}

/// A screen with Maple's "Move Folder to…" picker and trash sheets attached,
/// each given a destination of the second app's.
public struct SecondAppFileSheets: View {
  @State private var move = FolderMoveVM()
  @State private var trashResults: [AssetTrashItemResult]?
  @State private var trashBrowser: TrashBrowserContext?
  let folder: SecondAppServerFolder
  let onMove: (SecondAppServerFolder, String) -> Void

  /// What the second app's server holds in its trash, as Maple's rows.
  public static func trashRows(_ trashed: [(serverID: Int, path: String)]) -> [TrashBrowserRow] {
    trashed.map {
      TrashBrowserRow(
        id: String($0.serverID), displayName: ($0.path as NSString).lastPathComponent,
        trashedDate: nil, size: 0, originalRelativePath: $0.path)
    }
  }

  public init(
    folder: SecondAppServerFolder, onMove: @escaping (SecondAppServerFolder, String) -> Void
  ) {
    self.folder = folder
    self.onMove = onMove
    _trashResults = State(
      initialValue: [
        AssetTrashItemResult(
          displayName: "91.dng",
          outcome: .trashed(destination: .host(description: "Moved to the server's trash")))
      ])
    _trashBrowser = State(initialValue: .host(folder, title: "Server trash"))
  }

  public var body: some View {
    Button("Move folder") { move.begin(.host(folder), load: { [] }) }
      .folderMoveOverlay(vm: move) { prompt, destination in
        guard case .host(let moved) = prompt.target,
          let folder = moved.base as? SecondAppServerFolder
        else { return }
        onMove(folder, destination)
      }
      .assetTrashSheets(
        results: $trashResults, trashBrowserContext: $trashBrowser,
        onLoad: { Self.trashRows([(91, "2026/Trip/91.dng"), (92, "92.dng")]) },
        onRestore: { _ in .stale(reason: "This photo was already restored on another device.") },
        onPermanentlyDelete: { _ in .kept(notice: "Another copy of this photo is still in the library.") },
        onDismissBrowser: {},
        onRestoreFolder: { _ in .succeeded })
  }
}

#if os(iOS)
  /// The phone's "Move to" picker drilling through the second app's server.
  public struct SecondAppPhoneMovePicker: View {
    let assets: [AssetRef]
    let account: String
    let onMove: ([AssetRef.ID], SecondAppServerFolder) -> Void

    public init(
      assets: [AssetRef], account: String,
      onMove: @escaping ([AssetRef.ID], SecondAppServerFolder) -> Void
    ) {
      self.assets = assets
      self.account = account
      self.onMove = onMove
    }

    public var body: some View {
      let account = account
      PhoneAssetMovePicker(
        assets: assets,
        source: .host(
          PhoneHostMoveSource(
            rootPath: "/library",
            folders: { path in
              ["2026", "Trips"].map { .init(path: "\(path)/\($0)", name: $0) }
            },
            destination: { SecondAppServerFolder(account: account, path: $0) }))
      ) { ids, destination in
        guard case .host(let picked) = destination,
          let folder = picked.base as? SecondAppServerFolder
        else { return }
        onMove(ids, folder)
      }
    }
  }
#endif
