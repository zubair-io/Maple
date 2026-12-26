// AppShell+PhoneShell.swift — the iPhone shell.

import MapleCore
import MapleLibraryUI
import MapleTheme
import OSLog
import SwiftUI

#if os(iOS)
  import UIKit
#endif

extension AppShell {
  // MARK: - iPhone

  #if os(iOS)
    /// The library stack with the sources drawer over it, and the sheets its
    /// actions open.
    @ViewBuilder
    var phoneShell: some View {
      PhoneShell(
        libraryPath: $libraryPath,
        settingsRequest: $settingsRequest,
        isDrawerOpen: $isDrawerOpen,
        header: { folder in phoneBrowseHeader(for: folder) },
        browseDisplayMode: $browseDisplayMode,
        browseVM: browseVM,
        rootBrowseVM: phoneRootBrowseVM,
        sessions: $sessions,
        sessionBuffer: browseSessionBuffer,
        sidebar: { sharedSidebar },
        onGrantPhotosAccess: { grantPhotosAccessAndLoad() },
        onNavigateFolder: { url in navigateFolder(url) },
        onPrimeSession: { asset in await primeBrowseSession(for: asset) },
        onPrimeVisibleCell: { asset in await primeVisibleCellSession(for: asset) },
        onReadGridFilterMetadata: { asset in try await readGridFilterMetadata(for: asset) },
        makeEditSession: { asset in browseSession(for: asset) },
        onMergePanorama: { openPanoramaMerge() },
        onEditMetadata: { openBatchMetadata() },
        onBatchRename: { openBatchRename() },
        // #2653: grid Delete-key/context-menu trash.
        onTrashAssets: { ids in trashSelectedAssets(ids: Set(ids)) },
        onExport: { assets in beginPhoneBatchExport(assets) },
        onMove: canOfferPhoneMove ? { ids in beginPhoneAssetMove(ids) } : nil,
        clipboard: adjustmentClipboard
      )
      // Folder stack (#5674): see AppShell+PhoneFolderStack.swift.
      .onChange(of: librarySelection) { dropPhoneDrone() }
      .onChange(of: phoneFolderLocationKey) { reconcilePhoneFolderStack() }
      .onChange(of: libraryPath) { old, new in
        phoneLibraryPathChanged(from: old, to: new)
        if LibraryDestination.hasDrone(in: old), !LibraryDestination.hasDrone(in: new) {
          dronePanelClosed()
        }
      }
      .onChange(of: browseVM.query) { _, query in syncPhoneFolderQuery(query) }
      .onChange(of: folderRefreshGeneration) { refreshPhoneFolderSubfolders() }
      .onChange(of: ObjectIdentifier(browseVM)) {
        guard AgentEditService.shared.browseDelegate === agentBrowseAdapter else { return }
        agentBrowseAdapter.browseVM = browseVM
      }
      // M2: panorama merge cover for iPhone (#5662), over the library stack.
      .panoMergePresentation(isPresented: panoMergeIsPresented) { panoMergeView }
      .onChange(of: mode == .panoramaMerge) { wasOpen, isOpen in
        if wasOpen && !isOpen { releasePanoramaMerge() }
      }
      // M4: batch metadata editor sheet for iPhone — same sheet as Mac/iPad,
      // but presented over the library stack instead of the pane shell.
      .sheet(item: $batchMetadataVM) { vm in
        BatchMetadataSheet(vm: vm, onDismiss: { batchMetadataVM = nil })
      }
      // #2641: batch rename sheet for iPhone — same sheet as Mac/iPad,
      // presented over the library stack instead of the pane shell.
      .sheet(item: $batchRenameVM) { vm in
        BatchRenameSheet(vm: vm, onDismiss: { batchRenameVM = nil })
      }
      .sheet(item: $phoneBatchExport) { request in
        batchExportPanel(for: request)
      }
      .sheet(item: $phoneMoveRequest) { request in
        PhoneAssetMovePicker(
          assets: request.assets,
          source: request.source,
          onConfirm: { ids, destination in
            handleAssetDrop(ids: Set(ids), destination: destination, copy: false)
          }
        )
      }
      // #2646: same collision ask-flow + end-of-batch report as Mac/iPad,
      // reachable here via a source-tree row's "Move/Copy Selected Here"
      // menu item (drag itself is Mac/iPad only per the ticket). Same
      // shared helper as the Mac/iPad chain above — see its doc comment
      // for why that sharing matters.
      .assetDropSheets(
        collisionPrompt: $assetDropCollisionPrompt,
        collisionResolver: $assetDropCollisionResolver,
        results: $assetDropResults
      )
      // #2653: grid Delete-key/context-menu trash report + the in-app
      // Trash browser. See `AppShell+Trash.swift` / `TrashSheets.swift`.
      .assetTrashSheets(
        results: $assetTrashResults,
        trashBrowserContext: $trashBrowserContext,
        onLoad: { await loadTrashBrowserRows() },
        onRestore: { row in await restoreTrashBrowserRow(row) },
        onPermanentlyDelete: { row in await permanentlyDeleteTrashBrowserRow(row) },
        onDismissBrowser: { dismissTrashBrowser() }
      )
      // #2847: same "Move Folder to…" picker as Mac/iPad.
      .folderMoveOverlay(vm: folderMove) { prompt, destination in
        confirmFolderMove(prompt, destinationID: destination)
      }
    }
  #endif
}
