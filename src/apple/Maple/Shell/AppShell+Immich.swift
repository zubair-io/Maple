// AppShell+Immich.swift — opening an Immich server's timeline or album (#6259).

import MapleCore
import MapleLibraryUI
import SwiftUI

@MainActor
extension AppShell {
  @discardableResult
  func openImmich(server: URL, scope: ImmichSource.Scope) -> Task<Void, Never>? {
    restoreHandle.supersede()
    guard let saved = ImmichServerStore.server(for: server),
      let client = ImmichServerStore.client(for: server)
    else {
      browseVM.loadError = ImmichError.unauthorized
      return nil
    }
    let selection = LibrarySelection.host(ImmichSavedSelection(server: server, scope: scope))
    librarySelection = selection
    currentRootBookmark = nil
    return Task { @MainActor in
      // A later pick, or a superseded restore, owns the grid and the saved selection.
      let title = await immichTitle(for: saved, scope: scope, client: client)
      guard !Task.isCancelled, librarySelection == selection else { return }
      libraryTitle = title
      mode = .browse
      if let payload = ImmichSavedSelection(server: server, scope: scope).payload {
        SourceSelectionStore.save(.host(kind: ImmichSavedSelection.kind, payload: payload))
      }
      await browseVM.loadSource(ImmichSource(server: server, scope: scope, client: client))
      pruneSessionsForNewAssetList()
    }
  }

  /// The saved host selections this app can reopen on cold start: Immich's.
  func restoreHostSource(kind: String, payload: Data) -> HostSourceRestore {
    guard kind == ImmichSavedSelection.kind, let saved = ImmichSavedSelection(payload: payload),
      ImmichServerStore.server(for: saved.server) != nil
    else { return .unavailable }
    return .opening(openImmich(server: saved.server, scope: saved.scope))
  }

  private func immichTitle(
    for server: ImmichServer, scope: ImmichSource.Scope, client: ImmichClient
  ) async -> String {
    guard let albumID = scope.albumID else { return server.name }
    let album = try? await client.albums().first { $0.id == albumID }
    return album.map { "\(server.name) / \($0.albumName)" } ?? server.name
  }
}
