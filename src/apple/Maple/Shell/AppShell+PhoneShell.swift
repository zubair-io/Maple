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
    /// iPhone tab-bar shell (responsive-program S1a, #597) — bottom
    /// `TabView` with per-tab NavigationStacks (Library / Settings).
    /// Library tab content is `PhoneLibraryView`, which wraps the existing
    /// `AppShellIPhoneShell` drawer + center column; Settings embeds the
    /// existing `SettingsView`.
    @ViewBuilder
    var phoneTabShell: some View {
      PhoneTabShell(
        libraryPath: $libraryPath,
        settingsRequest: $settingsRequest,
        isDrawerOpen: $isDrawerOpen,
        mode: mode,
        selectedSession: selectedSession,
        libraryTitle: phoneRootTitle,
        browseDisplayMode: $browseDisplayMode,
        browseVM: browseVM,
        rootBrowseVM: phoneRootBrowseVM,
        sessions: $sessions,
        sessionBuffer: browseSessionBuffer,
        sidebar: { sharedSidebar },
        toolbarContent: { browseToolbarContent },
        onGrantPhotosAccess: { grantPhotosAccessAndLoad() },
        onNavigateFolder: { url in navigateFolder(url) },
        onOpenEditor: { asset in openEditor(for: asset) },
        onPrimeSession: { asset in await primeBrowseSession(for: asset) },
        onPrimeVisibleCell: { asset in await primeVisibleCellSession(for: asset) },
        onReadGridFilterMetadata: { asset in try await readGridFilterMetadata(for: asset) },
        makeEditSession: { asset in browseSession(for: asset) },
        onFullImageFallback: { mode = .browse },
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
      .onChange(of: phoneFolderLocationKey) { reconcilePhoneFolderStack() }
      .onChange(of: libraryPath) { old, new in phoneLibraryPathChanged(from: old, to: new) }
      .onChange(of: browseVM.gridFilter) { _, filter in syncPhoneFolderGridFilter(filter) }
      .onChange(of: folderRefreshGeneration) { refreshPhoneFolderSubfolders() }
      .onChange(of: ObjectIdentifier(browseVM)) {
        guard AgentEditService.shared.browseDelegate === agentBrowseAdapter else { return }
        agentBrowseAdapter.browseVM = browseVM
      }
      // M2: panorama merge cover for iPhone (#5662), over the tab shell.
      .panoMergePresentation(isPresented: panoMergeIsPresented) { panoMergeView }
      .onChange(of: mode == .panoramaMerge) { wasOpen, isOpen in
        if wasOpen && !isOpen { releasePanoramaMerge() }
      }
      // M4: batch metadata editor sheet for iPhone — same sheet as Mac/iPad,
      // but presented over the tab shell instead of the pane shell.
      .sheet(item: $batchMetadataVM) { vm in
        BatchMetadataSheet(vm: vm, onDismiss: { batchMetadataVM = nil })
      }
      // #2641: batch rename sheet for iPhone — same sheet as Mac/iPad,
      // presented over the tab shell instead of the pane shell.
      .sheet(item: $batchRenameVM) { vm in
        BatchRenameSheet(vm: vm, onDismiss: { batchRenameVM = nil })
      }
      .sheet(item: $phoneBatchExport) { request in
        BatchExportPanel(assets: request.assets) { asset in
          ensureSession(for: asset)
          guard let session = sessions[asset.id] else {
            throw FileOperationError.unsupportedSource("Could not prepare this photo for export.")
          }
          // A 100 MP session retains its decoded/render buffers. Release the
          // previous export before resolving the next photo, as the editor
          // does when its filmstrip switches assets (#1660).
          browseSessionBuffer.removeAll(keeping: [asset.id])
          if sessions.count > 1 { sessions = [asset.id: session] }
          return session
        }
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
