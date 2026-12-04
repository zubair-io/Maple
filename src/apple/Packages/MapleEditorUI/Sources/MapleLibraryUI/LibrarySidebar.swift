// LibrarySidebar.swift — Left panel. Ports the mockup's tree-style layout
// (docs/mockup.html, lines ~82-189):
//
//   Folders (+ button)                 ← SavedFolderStore-backed LRU
//     empty:  "No local folders" / "Add one"
//     list:   saved folders with DisclosureGroup for sub-folders (1 level)
//
//   Photos Library                     ← PhotoKitLibrary + PhotoKitSource filters
//     auth-denied:  "Grant Photos access" row
//     auth-granted: All Photos, Favorites, Picks, Rejects
//                   Albums — from PHAssetCollection.fetchAssetCollections(.album)
//
//   Connections                        ← SMB known-entry list
//     Network (SMB) — saved shares auto-connect via Keychain
//
// Selection state is UI-only (`@Binding var selection: LibrarySelection`).
// Callbacks fire when a row is activated; the shell does the actual work.

import MapleLibrary
import MapleTheme
import MapleUI
import Photos
import SwiftUI

#if os(macOS)
  import AppKit
#endif

// The `LibrarySidebar` is rendered both as the leading column of the
// tablet/desktop `NavigationSplitView` (`AppShellMacLayout`) and inside the
// iPhone drawer (`AppShellIPhoneDrawer.sidebarContent` via `AppShell.sharedSidebar`).

// MARK: - LibrarySidebar

public struct LibrarySidebar: View {
  @Binding var selection: LibrarySelection

  // Row-activation callbacks — the shell owns the actual source-load logic.
  let onAddFolder: () -> Void
  let onPickFolder: (SavedFolder) -> Void
  let onRemoveFolder: (SavedFolder) -> Void
  /// Invoked when the user taps a breadcrumb ancestor inside a saved
  /// folder. The shell resolves the passed bookmark for security scope
  /// and loads that URL's immediate contents into the grid.
  let onPickAncestor: (URL, Data) -> Void
  /// Source-tree context menu (#2645) — New Folder inside `url`, Rename
  /// `url` in place, Move to Trash `url` (recursive). `rootBookmark` is
  /// the nearest saved ancestor's security-scope bookmark, threaded down
  /// `FolderTreeRow` at every depth already.
  let onCreateFolder: (URL, Data, String) -> Void
  let onRenameFolder: (URL, Data, String) -> Void
  let onTrashFolder: (URL, Data) -> Void
  /// "Move Folder to…" (#2847) on a local descendant row — `(url,
  /// rootBookmark)`; the shell presents the destination picker.
  var onMoveFolder: ((URL, Data) -> Void)? = nil
  /// Drag-onto-source-tree (#2646), local folder rows. `ids == nil` means
  /// "use the current grid selection" — the "Move/Copy Selected Here"
  /// context-menu item's path; non-nil is the literal drag payload.
  /// `Bool` is `isCopy` (platform copy-modifier, or the explicit "Copy"
  /// menu item).
  var onDropAssets: (URL, Data, Set<AssetRef.ID>?, Bool) -> Void = { _, _, _, _ in }
  /// How many assets are currently selected in the grid — gates whether
  /// "Move/Copy Selected Here" appears in a folder row's context menu at
  /// all (no point offering it with nothing selected).
  var selectedAssetCount: Int = 0
  /// Bumped after any of the three actions above commits — re-triggers
  /// child enumeration on expanded rows (#2454-style generation counter;
  /// see `AppShell.folderRefreshGeneration`'s doc comment).
  var folderRefreshGeneration: Int = 0
  let onPickPhotosFilter: (PhotoKitFilter) -> Void
  let onRequestPhotosAccess: () -> Void
  /// Bumped by `AppShell` after the user grants PhotoKit access from the
  /// permission panel. The sidebar can't observe authorization directly —
  /// PhotoKit has no such publisher — and it deliberately does not touch
  /// PhotoKit while undecided, so this counter is what tells it to re-read
  /// the status, load albums, and subscribe to library changes (#2454).
  var photosAuthGeneration: Int = 0
  let onAddSMB: () -> Void
  let onPickSMB: (SMBCredentialStore.SavedShare) -> Void
  /// Source-tree context menu (#2645) — New Folder inside `parentPath`
  /// (share-relative, `"/"` for the share root or a subfolder path from
  /// the tree). SMB's sidebar tree (`SMBFolderTreeRow`, #2697) mirrors
  /// the local tree's shape.
  let onCreateSMBFolder: (SMBCredentialStore.SavedShare, String, String) -> Void
  /// Rename an SMB subfolder in place (#2697). Subfolder rows only —
  /// see `SMBFolderTreeRow`'s doc comment for why the share root itself
  /// doesn't offer Rename.
  var onRenameSMBFolder: (SMBCredentialStore.SavedShare, String, String) -> Void = { _, _, _ in }
  /// Recursively move an SMB subfolder into `.maple/trash` (#2697).
  /// Subfolder rows only, same reasoning as Rename.
  var onTrashSMBFolder: (SMBCredentialStore.SavedShare, String) -> Void = { _, _ in }
  /// "Move Folder to…" (#2847) on an SMB subfolder row — `(share, path)`.
  var onMoveSMBFolder: ((SMBCredentialStore.SavedShare, String) -> Void)? = nil
  /// Lazy-fetch a non-recursive subfolder listing for the SMB sidebar
  /// tree drill-down (#2697). Returns nil on auth/network failure.
  var onListSMBDir: (SMBCredentialStore.SavedShare, String) async -> [SMBFileOperations.DirEntry]? =
    { _, _ in nil }
  /// Drag-onto-source-tree (#2646) onto the connected SMB share's root —
  /// the only SMB drop target today (`AssetDropDestination.smb` carries
  /// only a `SavedShare`, no path — see `AssetDropTypes.swift`).
  /// Same `ids == nil` ⇒ "use the current grid selection" contract as
  /// `onDropAssets` above.
  var onDropAssetsSMB: (SMBCredentialStore.SavedShare, Set<AssetRef.ID>?, Bool) -> Void = {
    _, _, _ in
  }
  /// "Show Trash…" (#2653) — see `FolderTreeRow.onShowTrash`'s doc
  /// comment. `nil` on macOS (no in-app trash for local sources there).
  var onShowLocalTrash: ((URL, Data, String) -> Void)? = nil
  /// "Show Trash…" for a connected SMB share.
  var onShowSMBTrash: ((SMBCredentialStore.SavedShare) -> Void)? = nil
  /// An Immich server's timeline or album row (#6259).
  var onPickImmich: (URL, ImmichSource.Scope) -> Void = { _, _ in }
  /// OS file/folder drop-to-mount (#2649). Every row below that already
  /// installs a `.dropDestination(for: DraggedAssetPayload.self, …)`
  /// (`FolderTreeRow`, `SMBFolderTreeRow`) ALSO installs
  /// this as a second, same-view `.dropDestination(for: URL.self, …)` —
  /// SwiftUI does not fall a non-matching drop through to an ANCESTOR
  /// view's differently-typed `dropDestination` (a nested typed drop
  /// target claims-and-rejects a Finder drag rather than letting it
  /// bubble), so a window-level-only handler would leave every sidebar
  /// row dead to Finder drops — the single most intuitive drop target.
  /// Returns whether the drop was accepted, same contract as
  /// `AppShell.handleWindowDrop`. Default no-op keeps the preview/other
  /// call sites compiling.
  var onDropURLs: ([URL]) -> Bool = { _ in false }

  // Section-open state (mockup: chevron open/closed).
  @State private var showFolders = true
  @State private var showPhotos = true
  @State private var showConnections = true

  // Cached PhotoKit state. Re-read in `.task`; PhotoKit authorization cannot
  // be observed directly so we poll on appearance.
  @State private var photosStatus: PHAuthorizationStatus = .notDetermined
  @State private var albums: [PhotoKitAlbum] = []

  // Read from UserDefaults/Keychain on appearance; `refreshFolders()` reloads.
  @State private var savedFolders: [SavedFolder] = []
  @State private var selectedRowID: String?
  @State private var savedShares: [SMBCredentialStore.SavedShare] = []
  @State private var immichServers: [ImmichServer] = []

  /// False while the iPhone drawer is closed: reveals then jump without
  /// animation, so the drawer opens already on the selected row (#5674).
  @Environment(\.isSidebarPresented) private var isSidebarPresented
  @Environment(\.libraryHostSlots) private var hostSlots

  /// Token returned by `PhotoKitChangeObserver.subscribe` — held for the
  /// view's lifetime so we can unsubscribe in `.task`'s cancellation.
  @State private var photosChangeToken: UUID?

  public init(
    selection: Binding<LibrarySelection>,
    onAddFolder: @escaping () -> Void,
    onPickFolder: @escaping (SavedFolder) -> Void,
    onRemoveFolder: @escaping (SavedFolder) -> Void,
    onPickAncestor: @escaping (URL, Data) -> Void,
    onCreateFolder: @escaping (URL, Data, String) -> Void,
    onRenameFolder: @escaping (URL, Data, String) -> Void,
    onTrashFolder: @escaping (URL, Data) -> Void,
    onMoveFolder: ((URL, Data) -> Void)? = nil,
    onDropAssets: @escaping (URL, Data, Set<AssetRef.ID>?, Bool) -> Void = { _, _, _, _ in },
    selectedAssetCount: Int = 0,
    folderRefreshGeneration: Int = 0,
    onPickPhotosFilter: @escaping (PhotoKitFilter) -> Void,
    onRequestPhotosAccess: @escaping () -> Void,
    photosAuthGeneration: Int = 0,
    onAddSMB: @escaping () -> Void,
    onPickSMB: @escaping (SMBCredentialStore.SavedShare) -> Void,
    onCreateSMBFolder: @escaping (SMBCredentialStore.SavedShare, String, String) -> Void,
    onRenameSMBFolder: @escaping (SMBCredentialStore.SavedShare, String, String) -> Void = { _, _, _ in },
    onTrashSMBFolder: @escaping (SMBCredentialStore.SavedShare, String) -> Void = { _, _ in },
    onMoveSMBFolder: ((SMBCredentialStore.SavedShare, String) -> Void)? = nil,
    onListSMBDir: @escaping (SMBCredentialStore.SavedShare, String) async -> [SMBFileOperations.DirEntry]? = { _, _ in nil },
    onDropAssetsSMB: @escaping (SMBCredentialStore.SavedShare, Set<AssetRef.ID>?, Bool) -> Void = {
    _, _, _ in
  },
    onShowLocalTrash: ((URL, Data, String) -> Void)? = nil,
    onShowSMBTrash: ((SMBCredentialStore.SavedShare) -> Void)? = nil,
    onPickImmich: @escaping (URL, ImmichSource.Scope) -> Void = { _, _ in },
    onDropURLs: @escaping ([URL]) -> Bool = { _ in false }
  ) {
    self._selection = selection
    self.onAddFolder = onAddFolder
    self.onPickFolder = onPickFolder
    self.onRemoveFolder = onRemoveFolder
    self.onPickAncestor = onPickAncestor
    self.onCreateFolder = onCreateFolder
    self.onRenameFolder = onRenameFolder
    self.onTrashFolder = onTrashFolder
    self.onMoveFolder = onMoveFolder
    self.onDropAssets = onDropAssets
    self.selectedAssetCount = selectedAssetCount
    self.folderRefreshGeneration = folderRefreshGeneration
    self.onPickPhotosFilter = onPickPhotosFilter
    self.onRequestPhotosAccess = onRequestPhotosAccess
    self.photosAuthGeneration = photosAuthGeneration
    self.onAddSMB = onAddSMB
    self.onPickSMB = onPickSMB
    self.onCreateSMBFolder = onCreateSMBFolder
    self.onRenameSMBFolder = onRenameSMBFolder
    self.onTrashSMBFolder = onTrashSMBFolder
    self.onMoveSMBFolder = onMoveSMBFolder
    self.onListSMBDir = onListSMBDir
    self.onDropAssetsSMB = onDropAssetsSMB
    self.onShowLocalTrash = onShowLocalTrash
    self.onShowSMBTrash = onShowSMBTrash
    self.onPickImmich = onPickImmich
    self.onDropURLs = onDropURLs
  }

  public var body: some View {
    VStack(alignment: .leading, spacing: 0) {
      ScrollViewReader { proxy in
        ScrollView {
          // A section with nothing connected is omitted, separator included (#2925).
          // Photos is the exception: `LibrarySidebarVM.showsPhotosSection`.
          VStack(alignment: .leading, spacing: 0) {
            if let leadingSections = hostSlots.leadingSourceSections {
              leadingSections($selection)
              separator
            }
            if shouldRenderFoldersSection {
              foldersSection
              separator
            }
            photosSection
            if shouldRenderConnectionsSection {
              separator
              connectionsSection
            }
            if let hostSections = hostSlots.sourceSections {
              separator
              hostSections($selection)
            }
          }
          .padding(.vertical, 4)
        }
        .onPreferenceChange(SelectedFolderRowPreferenceKey.self) { selectedPath in
          selectedRowID = selectedPath
          guard let selectedPath else { return }
          revealFolderRow(selectedPath, proxy: proxy, instantly: !isSidebarPresented)
        }
        .onChange(of: selection) { _, newSelection in
          handleSelectionChange(newSelection, proxy: proxy)
        }
        .onChange(of: isSidebarPresented) { _, presented in
          guard presented, let id = revealRowID(for: selection) ?? selectedRowID else { return }
          revealFolderRow(id, proxy: proxy, instantly: true)
        }
      }
    }
    .background(MapleTokens.sidebar)
    .task {
      await refreshAll()
      subscribeToPhotoLibraryChangesIfAuthorized()
    }
    // Re-run once the user grants access from the permission panel: this
    // is the appearance-time work that was skipped while undecided.
    .onChange(of: photosAuthGeneration) { _, _ in
      Task { @MainActor in
        await refreshAll()
        subscribeToPhotoLibraryChangesIfAuthorized()
      }
    }
    // `.task` is implicitly cancelled when the view leaves the hierarchy;
    // unsubscribe alongside it. Without explicit cleanup the singleton
    // would accumulate dead handler references on every view rebuild.
    .onDisappear {
      if let token = photosChangeToken {
        PhotoKitChangeObserver.shared.unsubscribe(token)
        photosChangeToken = nil
      }
    }
    // Refresh the saved-folders list the moment the store changes — so a
    // folder just picked via .fileImporter shows up without a restart.
    .onReceive(
      NotificationCenter.default.publisher(for: SavedFolderStore.changedNotification)
    ) { _ in
      savedFolders = SavedFolderStore.load()
    }
    .onReceive(
      NotificationCenter.default.publisher(for: ImmichServerStore.changedNotification)
    ) { _ in
      immichServers = ImmichServerStore.servers()
    }
  }

  // MARK: - Section visibility (#2925)
  //
  // `shouldRender…`, deliberately not `shows…`: `showFolders` /
  // `showConnections` already exist a few lines up as the section
  // headers' expand/collapse state. A user can collapse a section that
  // has content, and a section with no content isn't drawn at all —
  // different questions, and near-identical names would invite reading
  // one as the other.

  private var shouldRenderFoldersSection: Bool {
    LibrarySidebarVM.showsFoldersSection(savedFolderCount: savedFolders.count)
  }

  private var shouldRenderConnectionsSection: Bool {
    LibrarySidebarVM.showsConnectionsSection(
      savedShareCount: savedShares.count, immichServerCount: immichServers.count)
  }

  // MARK: - Sections

  private var foldersSection: some View {
    Section {
      if showFolders {
        ForEach(savedFolders) { folder in
          FolderTreeRow(
            url: URL(fileURLWithPath: folder.path),
            displayName: folder.displayName,
            rootBookmark: folder.bookmark,
            depth: 0,
            selectedPath: selectedPathBinding,
            refreshGeneration: folderRefreshGeneration,
            onPick: { url in
              if url.path == folder.path {
                selection = .folder(path: folder.path)
                onPickFolder(folder)
              } else {
                selection = .folder(path: url.path)
                onPickAncestor(url, folder.bookmark)
              }
            },
            onRemove: {
              onRemoveFolder(folder)
              refreshFolders()
            },
            onCreateFolder: onCreateFolder,
            onRenameFolder: onRenameFolder,
            onTrashFolder: onTrashFolder,
            onMoveFolder: onMoveFolder,
            onShowTrash: onShowLocalTrash,
            onDropAssets: onDropAssets,
            onDropURLs: onDropURLs,
            selectedAssetCount: selectedAssetCount
          )
        }
      }
    } header: {
      SectionHeaderRow(
        title: "Folders",
        isOpen: $showFolders,
        trailing: {
          AddButton(action: onAddFolder)
            .accessibilityLabel("Add folder")
        }
      )
    }
  }

  // `emptyFolders` — the "No local folders / Add one" placeholder — was
  // removed with #2925. The section it lived in no longer renders when
  // there are no folders, and Settings → Sources took over adding the
  // first one.

  @ViewBuilder
  private var photosSection: some View {
    // The sidebar always shows the Photos Library filters, regardless of
    // authorisation status. Clicking one selects the filter but does NOT
    // trigger `PHPhotoLibrary.requestAuthorization` — the permission prompt
    // is fired only from the grid's empty-state "Grant Access" button, so
    // a first-time user isn't ambushed by a permission dialog just from
    // navigating the sidebar.
    Section {
      if showPhotos {
        NavItem(
          icon: "photo.on.rectangle",
          label: "All Photos",
          isSelected: selection == .photosFilter(.all)
        ) {
          selection = .photosFilter(.all)
          onPickPhotosFilter(.all)
        }
        // Favorites / Picks / Rejects smart-collection rows were
        // removed (#782): cull state belongs to the editor, not a
        // sidebar shortcut. `PhotoKitFilter` keeps those cases —
        // `PhotoKitSource` still filters on them — but they're no
        // longer surfaced here or as grid filter chips.
        if photosStatus == .authorized || photosStatus == .limited {
          albumsSubsection
        }
      }
    } header: {
      SectionHeaderRow(title: "Photos Library", isOpen: $showPhotos) {
        if PhotosAccessMemory.lostAccess(current: photosStatus) {
          // Access was granted in an earlier session but the grant
          // is gone (revoked in Settings, TCC reset by a re-signed
          // build, device restore). Warn passively — never re-prompt
          // without user input (#2851). Tapping routes to the grid's
          // permission panel, which owns the request/Settings flow.
          Button {
            selection = .photosFilter(.all)
            onPickPhotosFilter(.all)
          } label: {
            MuiIcon(name: "warning", size: .xs, filled: true)
              .font(.system(size: 12, weight: .semibold))
              .foregroundStyle(MapleTokens.warn)
              .frame(width: 28, height: 28)
              .contentShape(Rectangle())
          }
          .buttonStyle(.plain)
          .help("Photos access was removed. Click to reconnect.")
          .accessibilityLabel("Photos access was removed. Reconnect.")
        }
      }
    }
  }

  @ViewBuilder
  private var albumsSubsection: some View {
    // Thin separator + small-caps "Albums" subheader, per the mockup.
    Rectangle()
      .fill(MapleTokens.border)
      .frame(height: 0.5)
      .padding(.horizontal, 12)
      .padding(.vertical, 4)
    Text("ALBUMS")
      .font(MapleTokens.Typography.eyebrow)
      .foregroundStyle(MapleTokens.textMuted)
      .tracking(1.4)
      .padding(.horizontal, 24)
      .padding(.vertical, 4)
    if albums.isEmpty {
      Text("No albums")
        .font(MapleTokens.Typography.body)
        .foregroundStyle(MapleTokens.textMuted)
        .padding(.horizontal, 24)
        .padding(.vertical, MapleTokens.Spacing.rowVertical)
    } else {
      ForEach(albums) { album in
        NavItem(
          icon: "square.stack",
          label: album.title,
          isSelected: selection == .photosFilter(.album(id: album.id, title: album.title))
        ) {
          let f = PhotoKitFilter.album(id: album.id, title: album.title)
          selection = .photosFilter(f)
          onPickPhotosFilter(f)
        }
      }
    }
  }

  @ViewBuilder
  private var connectionsSection: some View {
    Section {
      if showConnections {
        ForEach(immichServers) { server in
          ImmichServerSidebarSection(server: server, selection: $selection, onOpen: onPickImmich)
        }
        if !savedShares.isEmpty {
          DisclosureRow(
            icon: "network",
            label: "Network (SMB)",
            hasChildren: !savedShares.isEmpty,
            onAdd: onAddSMB
          ) {
            ForEach(savedShares, id: \.self) { share in
              SMBShareSection(
                share: share,
                isSelected: selection == .smbShare(share),
                onPick: {
                  selection = .smbShare(share)
                  onPickSMB(share)
                },
                onListDir: onListSMBDir,
                onCreateFolder: { path, name in onCreateSMBFolder(share, path, name) },
                onRenameFolder: { path, newName in onRenameSMBFolder(share, path, newName) },
                onTrashFolder: { path in onTrashSMBFolder(share, path) },
                onMoveFolder: onMoveSMBFolder.map { callback in { path in callback(share, path) } },
                onDropAssets: { ids, isCopy in onDropAssetsSMB(share, ids, isCopy) },
                onDropURLs: onDropURLs,
                selectedAssetCount: selectedAssetCount,
                refreshGeneration: folderRefreshGeneration,
                onShowTrash: onShowSMBTrash.map { callback in { callback(share) } }
              )
            }
          }
        }
      }
    } header: {
      SectionHeaderRow(title: "Connections", isOpen: $showConnections)
    }
  }

  private var separator: some View {
    Rectangle()
      .fill(MapleTokens.border)
      .frame(height: 0.5)
      .padding(.vertical, 4)
  }

  // MARK: - Refresh

  /// Subscribe to PhotoKit library-change notifications so albums refresh
  /// the moment the user adds or removes one in another app.
  ///
  /// Gated on already having access, and that gate is the whole point: the
  /// subscription registers a `PHPhotoLibraryChangeObserver`, and
  /// registering one while authorization is `.notDetermined` IS an
  /// authorization request — it raised the system permission dialog at
  /// launch, before the user had touched anything (#2454). Nothing in this
  /// sidebar may reach PhotoKit until the user has opted in from the
  /// permission panel; `photosAuthGeneration` re-drives this afterwards.
  ///
  /// Subscriptions live on a process-wide singleton observer that PhotoKit
  /// registers exactly once per process, so calling this on every
  /// appearance is safe once the gate passes.
  @MainActor
  private func subscribeToPhotoLibraryChangesIfAuthorized() {
    guard photosStatus == .authorized || photosStatus == .limited else { return }
    guard photosChangeToken == nil else { return }
    photosChangeToken = PhotoKitChangeObserver.shared.subscribe {
      Task { @MainActor in
        await refreshAll()
      }
    }
  }

  /// Re-read persistent stores. Called on `.task` appearance.
  private func refreshAll() async {
    photosStatus = PhotoKitLibrary.authorizationStatus()
    refreshFolders()
    savedShares = await SMBCredentialStore.shared.savedShares()
    immichServers = ImmichServerStore.servers()
    if photosStatus == .authorized || photosStatus == .limited {
      albums = PhotoKitLibrary.userAlbums()
    }
  }

  private func refreshFolders() {
    savedFolders = SavedFolderStore.load()
  }

  /// The selected folder's path, so `FolderTreeRow` highlights the right row at any depth.
  private var selectedPathBinding: String? {
    if case .folder(let path) = selection { path } else { nil }
  }

  private func handleSelectionChange(_ newSelection: LibrarySelection, proxy: ScrollViewProxy) {
    switch newSelection {
    case .folder:
      if !showFolders { showFolders = true }
    case .smbShare:
      if !showConnections { showConnections = true }
    default:
      break
    }
    guard let id = revealRowID(for: newSelection) else { return }
    revealFolderRow(id, proxy: proxy, instantly: !isSidebarPresented)
  }

  private func revealRowID(for selection: LibrarySelection) -> String? {
    switch selection {
    case .folder(let path):
      return path
    case .smbShare(let share):
      return SidebarReveal.smbRowId(
        host: share.host, share: share.share, username: share.username, path: "", depth: 0)
    default:
      return nil
    }
  }

  /// An instant reveal happens out of sight, as the iPhone drawer opens, and
  /// lands the row near the top with its parents above it. A visible one
  /// scrolls only as far as needed, so a row already on screen stays put.
  private func revealFolderRow(_ id: String, proxy: ScrollViewProxy, instantly: Bool) {
    guard !instantly else {
      withAnimation(nil) { proxy.scrollTo(id, anchor: UnitPoint(x: 0.5, y: 0.2)) }
      return
    }
    withAnimation(.easeInOut(duration: 0.15)) { proxy.scrollTo(id) }
  }
}
