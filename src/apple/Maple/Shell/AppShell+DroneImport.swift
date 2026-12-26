// Opens the drone over the folder it was asked for from, and puts what it
// brings into the library.

import MapleCore
import MapleLibraryUI
import SwiftUI

#if os(iOS)
  import MapleDJI
  import MapleDroneUI

  /// The drone screen. It outlives being closed only while it is still copying,
  /// or holds a copy that can be carried on.
  struct DronePanelState {
    var model: DroneImportModel?
    var isOpen = false
    /// Gives access to the source the import copies into, which may not be the
    /// one that is open by the time it ends.
    var rootBookmark: Data?
    /// A folder that got originals while a photo or a selection was open.
    var foldersToReload: Set<URL> = []
  }

  extension EnvironmentValues {
    @Entry var dronePanel: DroneImportModel?
  }
#endif

@MainActor
extension AppShell {
  static let droneDestinationTarget = AnyHashable("drone-import")

  /// Bluetooth pairing and joining Wi-Fi are iPhone and iPad only.
  var droneImportAction: ((URL) -> Void)? {
    #if os(iOS)
      { folder in openDronePanel(into: folder) { DJIDroneSession() } }
    #else
      nil
    #endif
  }

  func moveDroneDestination(to folder: URL) {
    #if os(iOS)
      guard let model = dronePanel.model else { return }
      model.moveDestination(
        to: DroneImportDestination(
          name: folder.lastPathComponent, folder: folder, scope: model.destination.scope))
    #endif
  }

  /// Listing a folder again replaces its photos, so an open or selected one
  /// would be lost.
  var isHoldingPhotos: Bool {
    #if os(iOS)
      if libraryPath.contains(where: { $0.asset != nil }) { return true }
    #endif
    return mode != .browse || browseVM.isSelecting
  }

  func reloadDroneFolders() {
    #if os(iOS)
      guard !isHoldingPhotos else { return }
      let folders = dronePanel.foldersToReload
      dronePanel.foldersToReload = []
      for folder in folders { droneOriginalsLanded(in: folder) }
    #endif
  }

  #if os(iOS)
    func openDronePanel(into folder: URL, session: () -> DJIDroneSession) {
      if let kept = dronePanel.model?.destination.folder,
        !PhoneFolderLocation.samePath(kept.path, folder.path)
      {
        // A finished import that left something out waits only in its own folder.
        if dronePanel.model?.session.phase == .done {
          dronePanel.model?.session.close()
          dronePanel.model = nil
        }
        dronePanelClosed()
      }
      let model = dronePanel.model ?? newDroneImport(into: folder, session: session())
      if MapleShellKind.current == .phoneTab {
        libraryPath = LibraryDestination.folderEntries(in: libraryPath) + [.drone(model)]
      } else {
        withAnimation { dronePanel.isOpen = true }
      }
    }

    private func newDroneImport(into folder: URL, session: DJIDroneSession) -> DroneImportModel {
      let model = DroneImportModel(
        session: session,
        destination: DroneImportDestination(
          name: folder.lastPathComponent, folder: folder,
          scope: browseVM.currentScopeRoot ?? folder),
        hooks: droneImportHooks)
      dronePanel.model = model
      dronePanel.rootBookmark = currentRootBookmark
      return model
    }

    /// The browse model has no folder while it lists one again; the selection
    /// always does.
    private func isOpenFolder(_ folder: URL) -> Bool {
      guard case .folder(let path) = librarySelection else { return false }
      return PhoneFolderLocation.samePath(path, folder.path)
    }

    /// Takes the drone off the phone's stack, back to the folder under it.
    func dropPhoneDrone() {
      guard LibraryDestination.hasDrone(in: libraryPath) else { return }
      libraryPath = LibraryDestination.folderEntries(in: libraryPath)
    }

    /// Leaves the drone for the folder it was opened from, or one above it.
    func leaveDronePanel(for folder: URL) {
      let isHere = isOpenFolder(folder)
      if MapleShellKind.current == .phoneTab {
        if isHere {
          libraryPath = LibraryDestination.folderEntries(in: libraryPath)
        } else {
          openPhoneAncestor(folder)
        }
      } else {
        closeDronePanel()
        if !isHere { navigateFolder(folder) }
      }
    }

    func closeDronePanel() {
      guard dronePanel.isOpen else { return }
      withAnimation { dronePanel.isOpen = false }
      dronePanelClosed()
    }

    func dronePanelClosed() {
      if dronePanel.model?.leave() == false { dronePanel.model = nil }
    }

    private var droneImportHooks: DroneImportHooks {
      DroneImportHooks(
        onImported: { _, destination in droneOriginalsLanded(in: destination.folder) },
        onClose: {
          if MapleShellKind.current == .phoneTab { dropPhoneDrone() } else { closeDronePanel() }
        },
        onOpenFolder: { folder in leaveDronePanel(for: folder) },
        onShow: { destination in showDroneOriginals(in: destination.folder) },
        onChangeDestination: { chooseDroneDestination() },
        onStitch: { panoramas, destination in
          openPanoramaMerge(
            PanoMergeQueue(
              panoramas.map { panorama in
                panorama.originals.map { AssetRef(url: $0, scopeParentURL: destination.scope) }
              }))
        })
    }

    private func droneOriginalsLanded(in folder: URL) {
      guard !isHoldingPhotos else {
        dronePanel.foldersToReload.insert(folder)
        return
      }
      folderRefreshGeneration += 1
      if MapleShellKind.current == .phoneTab {
        reloadPhoneFolderLevels(
          receiving: .local(folderURL: folder, rootBookmark: dronePanel.rootBookmark ?? Data()))
      } else if isOpenFolder(folder) {
        let model = browseVM
        Task { await model.retryLastLoad() }
      }
    }

    private func showDroneOriginals(in folder: URL) {
      if !isOpenFolder(folder), let bookmark = dronePanel.rootBookmark,
        case .folder(let open) = librarySelection
      {
        leaveDronePanel(for: URL(fileURLWithPath: open, isDirectory: true))
        openSubFolder(url: folder, rootBookmark: bookmark)
      } else {
        leaveDronePanel(for: folder)
      }
    }

    private func chooseDroneDestination() {
      guard let destination = dronePanel.model?.destination else { return }
      folderMove.begin(
        .host(Self.droneDestinationTarget),
        wording: .init(title: "Import To", confirm: "Choose")
      ) {
        await Self.walkLocalTree(root: destination.scope, excluding: nil)
      }
    }
  #endif
}
