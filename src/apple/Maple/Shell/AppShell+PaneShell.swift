// AppShell+PaneShell.swift — the Mac and iPad three-pane shell.

import MapleCore
import MapleLibraryUI
import MapleTheme
import OSLog
import SwiftUI

#if os(iOS)
  import UIKit
#endif

extension AppShell {
  // MARK: - Mac / iPad

  /// On iPad nothing is drawn until the window's width is known: a split view
  /// that first appears with its sidebar open stays open in a narrow window,
  /// whatever its binding says (#6941).
  @ViewBuilder
  private var measuredShell: some View {
    #if os(iOS)
      if narrowPane.isMeasured { macShell } else { Color.clear }
    #else
      macShell
    #endif
  }

  /// Pane shell (macShell) wrapped in `GeometryReader` so that the
  /// width-derived `MapleLayout` env value flows to child views.
  /// Responsive-program S0a (#581).
  @ViewBuilder
  var paneShellWithLayout: some View {
    GeometryReader { proxy in
      measuredShell
        .environment(\.mapleLayout, MapleLayout.from(width: proxy.size.width))
        #if os(iOS)
          .onChange(of: MapleLayout.from(width: proxy.size.width) == .phone, initial: true) {
            paneResized(isNarrow: $1)
          }
        #endif
    }
    #if os(macOS)
      .background(WindowRelayoutNudge())
    #endif
    // #4326: Keyboard shortcuts for Open Folder (⌘O) and Settings (⌘,) on Mac
    // and iPad. Kept off the toolbar to avoid reserving empty toolbar slots
    // or glass capsules, and active across Browse, Preview, and Editor.
    .background {
      Group {
        Button("Open Folder") {
          showFilePicker = true
        }
        .keyboardShortcut("o", modifiers: .command)

        #if os(iOS)
          Button("Settings") {
            showAppSettings()
          }
          .keyboardShortcut(",", modifiers: .command)
        #endif
      }
      .hidden()
    }
    // OS file/folder drop-to-mount (#2649), macOS + iPad only — iPhone
    // renders `phoneShell` instead of this view. Routing lives in
    // `AppShell+FolderDrop.swift`; this modifier is the only wiring.
    .urlDropDestination(
      isTargeted: { targeted in
        isWindowDropTargeted = targeted
      },
      perform: { urls in
        handleWindowDrop(urls)
      }
    )
    .overlay {
      if isWindowDropTargeted {
        MapleTokens.primary.opacity(0.12)
          .overlay(Rectangle().strokeBorder(MapleTokens.primary, lineWidth: 3))
          .allowsHitTesting(false)
      }
    }
  }

  @ViewBuilder
  var macShell: some View {
    AppShellMacLayout(
      // Every image mode (`.preview`, `.editing`) collapses the browse
      // grid to the image surface.
      isFullImage: isImageOpen,
      // Fast Preview §1: the static Preview surface on `.preview`;
      // otherwise (i.e. `.editing`) the S5 EditorView. iPhone never
      // gets here — `phoneShell` is the iPhone path.
      usePreview: mode == .preview,
      columnVisibility: splitVisibilityBinding,
      compactColumn: compactColumnBinding,
      editorDetailVisible: $editorDetailVisible,
      libraryTitle: libraryTitle,
      selectedSession: selectedSession,
      browseDisplayMode: $browseDisplayMode,
      browseVM: browseVM,
      sessions: $sessions,
      sessionBuffer: browseSessionBuffer,
      sidebar: { sharedSidebar },
      toolbarContent: { browseToolbarContent },
      onGrantPhotosAccess: { grantPhotosAccessAndLoad() },
      onNavigateFolder: { url in navigateFolder(url) },
      // #2779: folder-tile drop target in the grid, routed into the
      // SAME `handleAssetDrop` entry point the sidebar's
      // `FolderTreeRow` uses — see `AppShell+AssetDrop.swift`.
      currentRootBookmark: currentRootBookmark,
      onDropAssetsOnFolder: { url, bookmark, ids, isCopy in
        handleAssetDrop(
          ids: ids, destination: .local(folderURL: url, rootBookmark: bookmark), copy: isCopy)
      },
      onOpenEditor: { asset in openEditor(for: asset) },
      onPrimeSession: { asset in await primeBrowseSession(for: asset) },
      onPrimeVisibleCell: { asset in await primeVisibleCellSession(for: asset) },
      onReadGridFilterMetadata: { asset in try await readGridFilterMetadata(for: asset) },
      onFullImageFallback: { mode = .browse },
      // S5 EditorView callbacks (#815). Dismiss returns to the browse
      // grid. Share (the export panel) is owned by `EditorView` itself
      // (#3403), so no host has to wire it.
      // Info reveals the DetailPanel third column — on the pane shell
      // the info/develop inspector is that column, not a sheet (the
      // iPhone-only Info sheet), so the button's job is to make sure
      // the column is visible (e.g. after the user collapsed it via
      // the Library toggle).
      // Fast Preview §1: the editor's back returns to Preview, not
      // straight to the grid (`grid → Preview → Editor` back stack).
      // #1879: the GPU-live present path never runs the CPU publish
      // tail that refreshes `ThumbnailDiskCache`, so without this
      // one-shot readback the Preview view (which paints from the
      // thumbnail pipeline) keeps showing the pre-edit render.
      onEditorDismiss: {
        if let id = browseVM.selectedID, let session = sessions[id] {
          // Strong `session` capture — the persist must finish even if
          // the session is later evicted from `sessions` (#2009).
          Task { await session.persistDisplayPreviewOnExit() }
        }
        mode = .preview
      },
      // Toggle the editor's Info inspector (#875 item 2). On the pane
      // shell the info surface is the right-hand inspector, shown via
      // `.inspector(isPresented:)` — toggling preserves the editor's
      // armed-tool / fine-mode state (#816), unlike a column swap.
      onEditorInfo: { withAnimation { editorDetailVisible.toggle() } },
      // #3402: a sibling picked from the editor's filmstrip rail stays in
      // the editor — see `AppShell+FilmstripNavigation.swift`. (Routing it
      // through `openEditor(for:)` landed on `imageOpenMode` = `.preview`.)
      onEditorSelectAsset: { asset in selectFilmstripSibling(asset) },
      // Fast Preview §1: Preview's Edit button flips the pane shell into
      // the S5 editor for the same asset. The grid primed a session on
      // cell appear, but a sibling reached by arrowing inside Preview
      // never went through a cell, and the selection-change prune
      // (`pruneInactiveSessions`) dropped everything else — so without
      // `ensureSession` here `selectedSession` was nil and the editor's
      // fallback ejected the user to the grid (#4713).
      onPreviewEdit: { asset in
        browseVM.selectedID = asset.id
        ensureSession(for: asset)
        mode = AppShellVM.editingMode(for: asset)
      },
      // Fast Preview §1: Preview's back returns to the browse grid.
      onPreviewDismiss: { mode = .browse },
      onLeavePhoto: { leavePhoto(to: $0) },
      // M2 panorama merge (#1236).
      onMergePanorama: { openPanoramaMerge() },
      // M4 batch metadata editor (#1629).
      onEditMetadata: { openBatchMetadata() },
      // #2641 batch rename.
      onBatchRename: { openBatchRename() },
      onExportRecipes: browseExportRecipesAction,
      onExport: browseExportAction,
      onMove: browseMoveAction,
      browseHeader: browseHeaderModel,
      // #2653: grid Delete-key/context-menu trash.
      onTrashAssets: { ids in trashSelectedAssets(ids: Set(ids)) },
      // #944 copy/paste/sync adjustments.
      clipboard: adjustmentClipboard
    )
    #if os(macOS)
      .sheet(item: $nativeExportSelection) { selection in
        NativeExportRecipePanel(assets: selection.assets) { asset in
          guard let session = selection.sessions[asset.id] else {
            throw NativeExportError.message("Could not prepare this photo for export.")
          }
          return session
        }
      }
    #endif
    #if os(iOS)
      .environment(\.dronePanel, dronePanel.isOpen ? dronePanel.model : nil)
      .onChange(of: phoneFolderLocationKey, initial: true) {
        refreshBrowseBackTarget()
        closeDronePanel()
      }
      .sheet(item: $settingsRequest) { request in
        NavigationStack {
          SettingsView(initialTab: request.tab)
        }
        .frame(minWidth: 540, minHeight: 480)
      }
      .sheet(item: $phoneBatchExport) { request in
        batchExportPanel(for: request)
      }
      .modifier(photoMoveSheet)
    #endif
    .sheet(item: $batchMetadataVM) { vm in
      BatchMetadataSheet(vm: vm, onDismiss: { batchMetadataVM = nil })
    }
    .sheet(item: $batchRenameVM) { vm in
      BatchRenameSheet(vm: vm, onDismiss: { batchRenameVM = nil })
        #if os(macOS)
          .frame(minWidth: 560, minHeight: 480)
        #endif
    }
    // #2646: drag-onto-source-tree collision ask-flow + end-of-batch
    // report. See `AppShell+AssetDrop.swift` / `AssetDropSheets.swift`.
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
    // #2847: "Move Folder to…" destination picker. See
    // `AppShell+FolderMove.swift` / `FolderMoveSheets.swift`.
    .folderMoveOverlay(vm: folderMove) { prompt, destination in
      confirmFolderMove(prompt, destinationID: destination)
    }
    // M2: panorama merge view (#5662): a sheet on Mac, a full-screen cover on
    // iPad; Cancel dismisses back to Browse and exits select mode.
    .panoMergePresentation(isPresented: panoMergeIsPresented) { panoMergeView }
    .onChange(of: folderRefreshGeneration) { Task { await browseVM.refreshSubfolders() } }
    .onChange(of: mode == .panoramaMerge) { wasOpen, isOpen in
      if wasOpen && !isOpen { releasePanoramaMerge() }
    }
    // Full-bleed editor (#1586): hide the sources sidebar — and close the
    // right inspector — when an image is open, so the canvas-first chrome
    // floats over a full-bleed canvas (matching the web/design, where the
    // floating filmstrip/dock replace the side panels). The sidebar
    // returns on dismiss; the Info button reopens the inspector.
    .onChange(of: mode) { _, newMode in
      StallWatchdog.shared.setActivity("\(newMode)")
      let imageOpen = (newMode == .preview || newMode == .editing)
      // Entering an image surface on the pane shell (iPad/Mac): drop every other
      // cached session so only the active asset's GPU + decoded buffers stay
      // resident. The open* actions cache every opened asset in `sessions`
      // and never prune, so two large RAWs held at once jetsam-killed iOS
      // (#1660). Covers the "select in grid, then open" path (selectedID
      // changed while browsing, so the watcher below didn't fire).
      if imageOpen { pruneInactiveSessions() }
      // The animated sidebar/inspector collapse read as janky on image
      // open/close — snap the column swap instantly, with animations
      // explicitly disabled so no ambient transaction re-animates it.
      var noAnim = Transaction()
      noAnim.disablesAnimations = true
      withTransaction(noAnim) {
        columnVisibility = imageOpen ? .detailOnly : visibilityWhileBrowsing
        if newMode == .editing { editorDetailVisible = false }
      }
    }
    // Filmstrip sibling switch (iPad/Mac) changes the active asset WITHOUT a
    // mode change — prune here too so the previous sibling's heavy resources
    // free before the new one renders.
    .onChange(of: browseVM.selectedID) { _, _ in
      pruneInactiveSessions()
      // #2638 — selection moved on (grid tap, arrow nav, filmstrip
      // sibling switch): a stale rename error or an armed-but-abandoned
      // edit field must not bleed onto the newly-focused asset's
      // filename row. `applyRenamed` already moves `selectedID` itself
      // to the new asset on a successful commit, so this is a no-op
      // for that path — it only fires for an unrelated selection
      // change while renaming/erroring.
      cancelRename()
    }
    // Foreground re-present (#1769, iOS): see the `scenePhase` property doc.
    // macOS windows aren't backgrounded the same way (presents aren't
    // discarded), so this is iOS-only.
    .onChange(of: scenePhase) { _, newPhase in
      #if os(iOS)
        if newPhase == .active {
          selectedSession?.representOnForeground()
        }
      #endif
      // #2009 — backgrounding is an exit for the preview persist: an
      // edit in flight (GPU frame not yet read back, or a captured frame
      // still in the idle-debounce window) must land before the app can
      // be suspended/killed. No-op unless a session is actively editing.
      if newPhase == .background, mode == .editing, let session = selectedSession {
        persistPreviewOnBackground(session)
      }
      #if os(iOS)
        // #2037 — a backgrounded app is jetsam's first victim; free every
        // session's decoded/tile/GPU buffers, including the active one's.
        // The currently-editing session (if any) is excluded here and
        // released instead from inside its own exit-persist completion
        // above, so its GPU frame is captured before the session closes.
        if newPhase == .background {
          let activeEditingID = (mode == .editing) ? browseVM.selectedID : nil
          releaseTransientMemoryForAllSessions(excluding: activeEditingID)
        }
      #endif
    }
  }

  /// The path line's way from Preview or the editor to a folder's grid.
  private func leavePhoto(to folder: URL?) {
    if mode == .editing, let session = selectedSession {
      Task { await session.persistDisplayPreviewOnExit() }
    }
    mode = .browse
    if let folder { navigateFolder(folder) }
  }

  /// Shared between the Mac/iPad NavigationSplitView and the iPhone
  /// drawer. Both shells fan the same 13 LibrarySidebar callbacks into
  /// AppShell action methods — keeping this as one computed property
  /// avoids the ~90-LOC duplicate that pre-slice-4 had between
  /// `librarySidebarView` and `iPhoneSidebar`.
  @ViewBuilder
  var sharedSidebar: some View {
    AppShellSidebar(
      selection: $librarySelection,
      onOpenPhoto: { url in DocumentOpenRouter.shared.handle(url) },
      onAddFolder: { showFilePicker = true },
      onPickFolder: { folder in
        showPhotosInCompactPane()
        openSavedFolder(folder)
      },
      onRemoveFolder: { folder in SavedFolderStore.remove(path: folder.path) },
      onPickAncestor: { url, bookmark in
        showPhotosInCompactPane()
        openSubFolder(url: url, rootBookmark: bookmark)
      },
      onCreateFolder: { url, bookmark, name in
        createLocalFolder(name: name, in: url, rootBookmark: bookmark)
      },
      onRenameFolder: { url, bookmark, newName in
        renameLocalFolder(url, to: newName, rootBookmark: bookmark)
      },
      onTrashFolder: { url, bookmark in
        trashLocalFolder(url, rootBookmark: bookmark)
      },
      onMoveFolder: { url, bookmark in
        beginLocalFolderMove(url, rootBookmark: bookmark)
      },
      onMoveSMBFolder: { share, path in
        beginSMBFolderMove(path, share: share)
      },
      // #2646: drag-onto-source-tree, and its "Move/Copy Selected
      // Here" keyboard/menu equivalent. All three row kinds share
      // one AppShell entry point (`handleAssetDrop`) — see
      // `AppShell+AssetDrop.swift`.
      onDropAssets: { url, bookmark, ids, isCopy in
        handleAssetDrop(
          ids: ids, destination: .local(folderURL: url, rootBookmark: bookmark), copy: isCopy)
      },
      onDropAssetsSMB: { share, ids, isCopy in
        handleAssetDrop(ids: ids, destination: .smb(share: share), copy: isCopy)
      },
      selectedAssetCount: browseVM.isSelecting
        ? browseVM.selectedAssets(sessions: sessions).count
        : browseVM.gridAssets(sessions: sessions).filter { $0.id == browseVM.selectedID }.count,
      folderRefreshGeneration: folderRefreshGeneration,
      onPickPhotosFilter: { filter in
        showPhotosInCompactPane()
        loadPhotos(filter: filter)
        #if os(iOS)
          withAnimation(reduceMotion ? nil : MapleTokens.Motion.drawer) {
            isDrawerOpen = false
          }
        #endif
      },
      onRequestPhotosAccess: { requestPhotosAccess() },
      photosAuthGeneration: photosAuthGeneration,
      onAddSMB: { showSMBSheet = true },
      onPickSMB: { share in
        showPhotosInCompactPane()
        connectSavedSMB(share)
      },
      onCreateSMBFolder: { share, parentPath, name in
        createSMBFolder(name: name, share: share, parentPath: parentPath)
      },
      onRenameSMBFolder: { share, path, newName in
        renameSMBFolder(path, to: newName, share: share)
      },
      onTrashSMBFolder: { share, path in
        trashSMBFolder(path, share: share)
      },
      onListSMBDir: { share, path in
        await listSMBSubdirectories(share: share, path: path)
      },
      // macOS Filesystem sources use the real OS Trash and have no
      // in-app Trash node — see `AppShell+Trash.swift`'s file header.
      // `showLocalTrashHandler` is `nil` on macOS so the sidebar's
      // "Show Trash…" item never appears there.
      onShowLocalTrash: showLocalTrashHandler,
      onShowSMBTrash: { share in
        trashBrowserContext = .smb(share)
      },
      onPickImmich: { server, scope in
        showPhotosInCompactPane()
        openImmich(server: server, scope: scope)
      },
      // OS file/folder drop-to-mount (#2649) — every sidebar row also
      // installs its OWN `URL.self` drop target (see
      // `LibrarySidebar.onDropURLs`'s doc comment for why a
      // window-level-only handler leaves rows dead to Finder drags);
      // all of them share this one entry point, same as the window.
      onDropURLs: { urls in handleWindowDrop(urls) }
    )
  }
}
