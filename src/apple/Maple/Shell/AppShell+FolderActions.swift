// AppShell+FolderActions.swift — local-folder source loading + security-scope
// lifecycle, lifted out of AppShell.swift as part of the multi-PR split
// tracked in #123 (slice 3).
//
// Contents:
//   • loadFolder / navigateFolder / openEditor / openSubFolder /
//     openSavedFolder — the filesystem-picker + sub-folder drill-down flows
//   • (restoreLastSource / autoPickInitialSource live in
//     AppShell+SourceRestore.swift since #3773)
//   • ensureSession — lazy per-asset EditSession creation (called from
//     BrowseGrid cell .onAppear)
//   • claimScope / releaseScope — macOS sandbox security-scope lifecycle
//
// These methods read/write `@State` properties on `AppShell` (e.g.
// `librarySelection`, `mode`, `browseVM`, `sessions`, …). Extensions in the
// same module share storage with the parent struct, so the move was
// possible without restructuring state ownership — but the `@State`
// declarations on `AppShell` had to drop `private` to default-internal so
// this file (and the sibling PhotoKit extension) can see them.
//
// The extension is annotated `@MainActor` so the inner methods can drop
// their per-method `@MainActor` annotations and still mutate state. We
// kept the per-method annotations on the spot for now to minimise diff
// noise; they're redundant-but-harmless inside a MainActor extension.

import MapleCore
import MapleLibraryUI
import SwiftUI
import os

private let folderActionsLog = Logger(subsystem: "app.justmaple.aperture", category: "appshell")

@MainActor
extension AppShell {
  // MARK: - Folder flows

  @MainActor
  func loadFolder(url: URL) {
    restoreHandle.supersede()
    // Claim scope on the picker URL FIRST, before any filesystem read.
    // The picker returns a scope-backed URL; claim it before enumeration
    // so the sandbox grants both the listing and later background reads.
    claimScope(for: url)
    ICloudLog.record(url)
    // Invalidate the OLD folder's bookmark in the SAME synchronous
    // prefix as the `claimScope` call above — `activeScopeURL` just
    // flipped to `url`, but the real bookmark for `url` isn't known
    // until `FilesystemSource.open` resolves inside the `Task` below.
    // Leaving the previous folder's (real, but now-mismatched) bookmark
    // in place until then would let a drop-to-mount read (#2649 review
    // finding I2) pair the NEW `activeScopeURL` with the OLD bookmark.
    currentRootBookmark = nil

    // `url` here came from `.fileImporter` which returns a scope-backed
    // URL — propagate it to the VM so each synthesised AssetRef carries
    // the scope reference through to the pipeline / loader.
    browseVM.currentScopeRoot = url
    let selection = LibrarySelection.folder(path: url.path)
    librarySelection = selection
    libraryTitle = url.lastPathComponent
    mode = .browse
    let model = browseVM
    model.beginLoadingFilesystemFolder()
    let startedLoad = model.beginNavigation()
    Task { @MainActor in
      defer { model.finishAbandonedLoad(startedLoad) }
      guard !Task.isCancelled, model.isCurrent(startedLoad) else { return }
      await ThumbnailLoader.shared.cancelAll()
      guard !Task.isCancelled, model.isCurrent(startedLoad), librarySelection == selection
      else { return }
      await ThumbnailDiskCache.shared.configure(folderURL: url)
      guard !Task.isCancelled, model.isCurrent(startedLoad), librarySelection == selection
      else { return }
      await RenderedPreviewCache.shared.configure(folderURL: url)
      guard !Task.isCancelled, model.isCurrent(startedLoad), librarySelection == selection
      else { return }
      await model.loadFolder(url: url)
      guard !Task.isCancelled, librarySelection == selection else { return }
      pruneSessionsForNewAssetList()
      #if DEBUG
        // Staged performance fixtures must not become user recent folders.
        if ProcessInfo.processInfo.arguments.contains("--uitest-browse") { return }
      #endif
      let fs = FilesystemSource()
      do {
        try await fs.open(folderURL: url)
        if let data = await fs.persistableBookmark {
          guard !Task.isCancelled, librarySelection == selection else { return }
          currentRootBookmark = data
          // The scroll measurement's throwaway folder is opened like any
          // other but must not become the user's last or recent folder (#6048).
          guard GridScrollRunRequest.current == nil else { return }
          SourceSelectionStore.save(.filesystem(bookmark: data))
          SavedFolderStore.upsert(
            SavedFolder(
              path: url.path,
              displayName: url.lastPathComponent,
              bookmark: data,
              lastOpened: Date()
            ))
        }
      } catch {
        // Non-fatal — next launch simply lands on the empty state.
      }
    }
  }

  /// Single-click on a sub-folder cell in the explorer grid. Navigates into
  /// the sub-folder using the currently-active root bookmark for security
  /// scope.
  @MainActor
  func navigateFolder(_ url: URL) {
    #if os(iOS)
      // iPhone pushes the subfolder as its own stack level (#5674); the
      // loads below then fill the new level's model, not the parent's.
      pushPhoneFolderLevel(url)
    #endif
    guard let bookmark = currentRootBookmark else {
      // Fall back to a plain loadFolder — works for folders inside the
      // user's security-scope, fails silently for sandboxed reads.
      // Keep whatever scope root is already active.
      let selection = LibrarySelection.folder(path: url.path)
      librarySelection = selection
      libraryTitle = url.lastPathComponent
      let model = browseVM
      model.beginLoadingFilesystemFolder()
      let startedLoad = model.beginNavigation()
      Task { @MainActor in
        defer { model.finishAbandonedLoad(startedLoad) }
        guard !Task.isCancelled, model.isCurrent(startedLoad) else { return }
        await ThumbnailLoader.shared.cancelAll()
        guard !Task.isCancelled, model.isCurrent(startedLoad), librarySelection == selection
        else { return }
        await model.loadFolder(url: url)
        guard !Task.isCancelled, librarySelection == selection else { return }
        pruneSessionsForNewAssetList()
      }
      return
    }
    openSubFolder(url: url, rootBookmark: bookmark)
  }

  /// Open an image from a NON-tap path (deep link, document open). Grid taps
  /// don't route through here — the grids call the shell-provided open
  /// callback directly (iPhone pushes `.preview` onto its NavigationStack;
  /// the pane shell flips `mode`). This method mirrors that split so a
  /// deep-link / document-open lands the photo the same way a tap would.
  ///
  /// Fast Preview §1: opening now targets the fast static Preview surface
  /// (`.preview`), not the editor directly.
  @MainActor
  func openEditor(for asset: AssetRef) {
    // Make sure the session exists (usually pre-created by primeSessions…).
    // Same bookkeeping the editor's filmstrip sibling switch uses
    // (`selectFilmstripSibling`, #3402) — only the landing `mode` differs.
    let ensured = AppShellVM.ensureSession(
      for: asset, in: &sessions, adopting: browseSessionBuffer,
      remoteStore: { remoteSidecarStore(for: asset) })
    Task { await ensured.session.loadSidecar() }
    browseVM.selectedID = asset.id
    #if os(iOS)
      // iPhone: the shell renders images via the library's
      // NavigationStack, NOT the pane-shell `mode`. Push `.preview` onto that
      // stack (same target as a grid tap) so deep-link / document-open
      // actually surface the photo — `mode = .preview` alone would leave the
      // grid on screen because `PhoneShell` never consumes `mode`
      // to pick the center surface; only the `libraryPath` push does. Reset
      // the photo first so an in-flight editor push is replaced, not
      // stacked under, the new open. The folder levels stay.
      if MapleShellKind.current == .phoneTab {
        libraryPath = LibraryDestination.folderEntries(in: libraryPath) + [.preview(asset)]
        return
      }
      closeDronePanel()
    #endif
    // Mac/iPad pane shell: flip the center column to the Preview surface.
    mode = imageOpenMode
  }

  /// Open a sub-folder inside a previously-saved top-level folder. Uses the
  /// root's bookmark to claim security scope (child URLs inherit it), loads
  /// the sub-folder's immediate children into the grid, and marks the
  /// sub-folder as the current library selection. Does NOT persist to
  /// `SavedFolderStore` — only top-level folders live in the recent list.
  ///
  /// `onComplete` runs after `browseVM.assets` has actually been replaced
  /// (the load happens inside this method's own `Task`) — the drop-to-mount
  /// flow (#2649) uses it to select specific dropped files only once
  /// they're guaranteed to exist in `browseVM.assets`.
  @MainActor
  func openSubFolder(url: URL, rootBookmark: Data, onComplete: (@MainActor () -> Void)? = nil) {
    let selection = LibrarySelection.folder(path: url.path)
    librarySelection = selection
    libraryTitle = url.lastPathComponent
    currentRootBookmark = rootBookmark
    mode = .browse
    let model = browseVM
    model.beginLoadingFilesystemFolder()
    let startedLoad = model.beginNavigation()
    Task { @MainActor in
      defer { model.finishAbandonedLoad(startedLoad) }
      guard !Task.isCancelled, model.isCurrent(startedLoad), librarySelection == selection
      else { return }
      // Claim security scope via the root's bookmark. Child URLs live
      // inside the same scope on macOS, so a sandboxed read works.
      let rootURL: URL?
      if case .resolved(let resolvedURL, let current) = SavedFolderBookmark.resolve(rootBookmark) {
        rootURL = resolvedURL
        if current != rootBookmark, currentRootBookmark == rootBookmark {
          currentRootBookmark = current
        }
      } else {
        rootURL = nil
      }
      // Hold scope open for the whole browse session — the URL must be
      // bookmark-resolved (not built from `URL(fileURLWithPath:)`), so
      // we claim on `rootURL`. Sub-folder URLs inherit the scope.
      if let rootURL { claimScope(for: rootURL) }
      // Propagate the scope-backed root to the VM so synthesised
      // AssetRefs carry it (enables sandboxed Rust FFI reads).
      model.currentScopeRoot = rootURL
      // #4150: discovery must not publish tiles against the previous
      // folder's cache, and cache I/O requires the claimed root scope.
      await ThumbnailLoader.shared.cancelAll()
      guard !Task.isCancelled, model.isCurrent(startedLoad), librarySelection == selection
      else { return }
      await ThumbnailDiskCache.shared.configure(folderURL: url)
      guard !Task.isCancelled, model.isCurrent(startedLoad), librarySelection == selection
      else { return }
      await RenderedPreviewCache.shared.configure(folderURL: url)
      // Non-recursive walk of the sub-folder — the grid shows only
      // RAWs directly inside it, matching Finder-style drill-down.
      guard !Task.isCancelled, model.isCurrent(startedLoad), librarySelection == selection
      else { return }
      await model.loadFolder(url: url)
      guard !Task.isCancelled, librarySelection == selection else { return }
      pruneSessionsForNewAssetList()
      onComplete?()
    }
  }

  /// Re-open a folder the user previously picked, using its stored bookmark
  /// so we don't retrigger the system picker.
  @MainActor
  @discardableResult
  func openSavedFolder(_ folder: SavedFolder) -> Task<Void, Never> {
    restoreHandle.supersede()
    // The bookmark may follow a move. The sidebar identifies this row by its saved path.
    let selection = LibrarySelection.folder(path: folder.path)
    librarySelection = selection
    libraryTitle = folder.displayName
    // Invalidate (not "set to the new value") synchronously — `folder.
    // bookmark` only becomes a TRUE pairing with `activeScopeURL` once
    // `claimScope(for:)` below actually runs, which happens later
    // inside the `Task`. Setting the real value here would let a
    // drop-to-mount read (#2649 review finding I2) observe
    // `librarySelection`/`currentRootBookmark` already pointing at this
    // folder while `activeScopeURL` still names the PREVIOUS one — a
    // torn pairing that resolves a stale/wrong root's bookmark. `nil`
    // is a safe degraded state: a reader mid-transition just sees "no
    // settled bookmark yet" and falls through to a fresh mount.
    currentRootBookmark = nil
    mode = .browse
    let model = browseVM
    model.beginLoadingFilesystemFolder()
    let startedLoad = model.beginNavigation()
    // Resolve the bookmark, claim security scope, then run the native
    // filesystem walker (which populates `subfolders` + `assets`). We
    // deliberately avoid `loadSource(fs)` here — that path is for sources
    // without a URL model (PhotoKit / SelfHosted) and doesn't surface
    // sub-folders.
    return Task { @MainActor in
      defer { model.finishAbandonedLoad(startedLoad) }
      guard !Task.isCancelled, model.isCurrent(startedLoad) else { return }
      await ThumbnailLoader.shared.cancelAll()
      guard !Task.isCancelled, model.isCurrent(startedLoad), librarySelection == selection
      else { return }
      guard
        case .resolved(let folderURL, let bookmark) = SavedFolderBookmark.resolve(folder.bookmark)
      else {
        model.loadError = CocoaError(.fileReadNoPermission)
        return
      }
      // Hold scope open for the whole browse session — detached render
      // tasks (thumbnails, editor) need process-wide scope when they
      // eventually call into Rust. The previous `defer { stop }` released
      // before any of them ran, which is why Rust saw EPERM.
      claimScope(for: folderURL)
      // Same synchronous prefix as `claimScope` above (no `await`
      // between them) — `activeScopeURL` and `currentRootBookmark`
      // become consistent in the same tick, closing the I2 gap.
      currentRootBookmark = bookmark
      // Scope-backed root for the VM so AssetRefs carry the token.
      model.currentScopeRoot = folderURL
      let prepareCache: @MainActor () async -> Void = {
        let accessing = folderURL.startAccessingSecurityScopedResource()
        defer { if accessing { folderURL.stopAccessingSecurityScopedResource() } }
        var isDirectory: ObjCBool = false
        guard FileManager.default.fileExists(atPath: folderURL.path, isDirectory: &isDirectory),
          isDirectory.boolValue
        else { return }
        // These caches create `.maple` inside their root. Never configure
        // them while the source is absent: that would recreate a missing
        // folder and turn a disconnect into a misleading empty listing.
        await ThumbnailDiskCache.shared.configure(folderURL: folderURL)
        await RenderedPreviewCache.shared.configure(folderURL: folderURL)
      }
      await prepareCache()
      guard !Task.isCancelled, model.isCurrent(startedLoad), librarySelection == selection
      else { return }
      await model.loadFolder(url: folderURL, prepareRetry: prepareCache)
      guard !Task.isCancelled, librarySelection == selection else { return }
      pruneSessionsForNewAssetList()
      SourceSelectionStore.save(.filesystem(bookmark: bookmark))
      SavedFolderStore.upsert(
        SavedFolder(
          path: folder.path,
          displayName: folder.displayName,
          bookmark: bookmark,
          lastOpened: Date()
        ))
    }
  }

  // MARK: - Sessions

  @MainActor
  /// Create sessions only for realized cells. Browse's cancellable task
  /// owns hydration; explicit image opens retry it if scrolling cancelled it.
  func ensureSession(for asset: AssetRef) {
    let session = browseSession(for: asset)
    Task { await session.loadSidecar() }
  }

  func primeBrowseSession(for asset: AssetRef) async {
    let session = browseSession(for: asset)
    await session.loadSidecar()
  }

  /// A cell scrolled into view: its session waits in `browseSessionBuffer`
  /// so the shared `sessions` dictionary is not written once per cell (#6130).
  /// It reads only the culling the tile shows; opening the photo hydrates
  /// the rest (#6464).
  func primeVisibleCellSession(for asset: AssetRef) async {
    if let existing = sessions[asset.id] ?? browseSessionBuffer.session(for: asset.id) {
      await existing.loadCullingForBrowse()
      return
    }
    let session = AppShellVM.makeSession(
      for: asset,
      remoteStore: { remoteSidecarStore(for: asset) })
    browseSessionBuffer.stage(session, for: asset.id)
    scheduleBrowseSessionFlush()
    await session.loadCullingForBrowse()
  }

  func scheduleBrowseSessionFlush() {
    // A continuous scroll never pays the whole-grid update; a pause pays it once.
    browseSessionBuffer.drainWhenQuiet(after: .milliseconds(300)) { staged in
      sessions.merge(staged) { existing, _ in existing }
    }
  }

  /// The session for `id` if one exists, including one still waiting in the
  /// buffer, which is moved into `sessions`. Action-time use only.
  func existingSession(for id: AssetRef.ID) -> EditSession? {
    browseSessionBuffer.adopt(id, into: &sessions)
  }

  /// Read filter facts without creating an EditSession or decoding image
  /// metadata for every asset in a large folder. The same source-aware
  /// store resolver used by editing covers PhotoKit and SMB assets.
  func readGridFilterMetadata(for asset: AssetRef) async throws -> GridFilterMetadata {
    let store: any SidecarStoreProtocol
    if let url = asset.primaryURL {
      store = XMPSidecarStore(rawURL: url)
    } else if let remote = remoteSidecarStore(for: asset) {
      store = remote
    } else {
      throw ImageSourceError.unsupported("No sidecar reader for \(asset.displayName)")
    }
    var camera: String?
    if let url = asset.primaryURL {
      camera = try await FileReads.run(url, qos: .utility) {
        ImageMetadataReader.readCameraModel(from: url)
      }
    }
    return try await GridFilterMetadata.read(from: store, camera: camera ?? "")
  }

  func browseSession(for asset: AssetRef, smbSource: SMBSource? = nil) -> EditSession {
    AppShellVM.ensureSession(
      for: asset,
      in: &sessions,
      adopting: browseSessionBuffer,
      remoteStore: { remoteSidecarStore(for: asset, smbSource: smbSource) }
    ).session
  }

  /// The sidecar store a sourceless (no `primaryURL`) asset persists to,
  /// resolved from its provenance. Every `EditSession` construction site
  /// in the shell goes through this (#4712) — `browseSession`, the
  /// filmstrip sibling switch and `openEditor` — so a PhotoKit / SMB asset can never get a store-less session by taking a different
  /// door. A `nil` here for a sourced asset is a lost-edits condition, so
  /// it is logged.
  func remoteSidecarStore(
    for asset: AssetRef, smbSource: SMBSource? = nil
  ) -> (any SidecarStoreProtocol)? {
    let store = resolveRemoteSidecarStore(for: asset, smbSource: smbSource)
    if store == nil, asset.primaryURL == nil, asset.stableID != nil {
      let provenance = String(describing: asset.thumbnailProvenance)
      folderActionsLog.error(
        "no sidecar store for sourced asset \(asset.displayName) provenance=\(provenance, privacy: .public); edits stay session-local"
      )
    }
    return store
  }

  private func resolveRemoteSidecarStore(
    for asset: AssetRef, smbSource: SMBSource?
  ) -> (any SidecarStoreProtocol)? {
    guard let assetID = asset.stableID else { return nil }
    switch asset.thumbnailProvenance {
    case .photoKit:
      // #2555: route through PhotoKitSidecarStore instead of nil
      // so edits persist into AppSupportSidecarStore (keyed by
      // this PHAsset's localIdentifier, i.e. `assetID` here — see
      // AssetRef's PhotoKit init doc). Without this, edits to
      // Photos-library photos lived only in this session's
      // in-memory EditSession. `try?` degrades to session-local (the pre-fix
      // behaviour) on the same rare failure `PhotoKitSource.init`
      // already tolerates — an unavailable Application Support
      // directory.
      return try? PhotoKitSidecarStore(phassetLocalId: assetID)
    case .smb:
      // SMB (network share)-backed asset (#2674). Resolve the
      // sidecar store via the CONNECTED `SMBSource` actor the
      // browse session already holds — `connectSMB` sets
      // `browseVM.currentSource` to the same instance that
      // enumerated this asset; the ref carries the listed share
      // path, because byte-identical copies share a maple_id
      // (#4705). If the source has since been replaced
      // (browsed to a different share/folder before this cell's
      // `.onAppear` fired) there is no live connection to use and
      // the edit stays session-local — same degrade-to-nil
      // contract `PhotoKit`'s `try?` above already accepts on its
      // own rare failure path.
      guard let smb = smbSource ?? browseVM.currentSource as? SMBSource,
        let ref = asset.smbMutationRef
      else { return nil }
      return SMBSidecarStore(source: smb, ref: ref)
    case .remote:
      guard let server = asset.immichServer, let client = ImmichServerStore.client(for: server)
      else { return nil }
      return try? ImmichSidecarStore(server: server, assetID: assetID, client: client)
    case nil:
      return nil
    }
  }

  // MARK: - Security scope lifecycle

  /// Claim security scope on the given URL for the whole current browse
  /// session. Releases any prior claim. `url` MUST be a bookmark-resolved
  /// URL (from `URL(resolvingBookmarkData:)`) — plain `URL(fileURLWithPath:)`
  /// is NOT scope-backed on macOS and the start call silently no-ops.
  @MainActor
  func claimScope(for url: URL) {
    // Drop the prior claim first — reclaiming on the same URL is fine,
    // but we must release the old one before switching folders.
    releaseScope()
    let ok = url.startAccessingSecurityScopedResource()
    if ok { activeScopeURL = url }
  }

  @MainActor
  func releaseScope() {
    if let prev = activeScopeURL {
      prev.stopAccessingSecurityScopedResource()
      activeScopeURL = nil
    }
  }
}
