// ImmichServerSidebarSection.swift — one Immich server in the sidebar's
// Connections section (#6259): its timeline, then its albums, loaded when
// the row first appears.

import MapleLibrary
import SwiftUI

struct ImmichServerSidebarSection: View {
  let server: ImmichServer
  @Binding var selection: LibrarySelection
  let onOpen: (URL, ImmichSource.Scope) -> Void

  @State private var albums: [ImmichAlbum] = []

  var body: some View {
    DisclosureRow(icon: "dns", label: server.name, hasChildren: true, onAdd: nil) {
      item(icon: "photo_library", label: "Timeline", scope: .timeline)
      ForEach(albums) { album in
        item(icon: "photo_album", label: album.albumName, scope: .album(id: album.id))
      }
    }
    .task(id: server.id) {
      albums = (try? await ImmichServerStore.client(for: server.id)?.albums()) ?? []
    }
  }

  private func item(icon: String, label: String, scope: ImmichSource.Scope) -> some View {
    let target = LibrarySelection.host(ImmichSavedSelection(server: server.id, scope: scope))
    return NavItem(icon: icon, label: label, isSelected: selection == target, indent: 44) {
      selection = target
      onOpen(server.id, scope)
    }
  }
}
