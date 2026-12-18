// AppShell.swift — root composition for the SwiftUI shell.
//
// This file is intentionally thin: it owns the cross-shell `@State`
// (selection, sessions, sheet flags, …) and stitches together three
// siblings that do the actual layout work:
//
//   • AppShellSidebar      — `LibrarySidebar` wrapper with all 13
//                            callbacks fanned out (file: AppShellSidebar.swift)
//   • AppShellMacLayout    — Mac/iPad NavigationSplitView, Browse +
//                            Full-image variants  (file: AppShellMacLayout.swift)
//   • PhoneTabShell        — iPhone bottom-tab shell (Library / Settings)
//                            with a per-tab NavigationStack.
//                            (file: PhoneTabShell.swift, #if os(iOS);
//                            wraps PhoneLibraryView → AppShellIPhoneShell)
//
// Action methods live in sibling extensions (slice 3):
//   • AppShell+FolderActions   — local folder source + sandbox scope
//   • AppShell+PhotoKitActions — PhotoKit + SMB
//   • AppShell+UITestFixture   — UITest cold-start fast path (slice 6, #if DEBUG)
//
// Toolbar content is its own struct (slice 2):
//   • AppShellToolbar.swift     — shared Browse/Full-image content
//   • AppShellIPhoneToolbar.swift — iPhone-only hamburger + Info (slice 6, #if os(iOS))
//
// Keyboard shortcuts per spec § 09:
//   Stars 1-5, P/X/U flags — handled in BrowseGrid
//   Arrow navigation       — handled in BrowseGrid
//   ⌘O open folder         — fileImporter
//   ⌘\ sidebar toggle      — NavigationSplitView column visibility

import MapleCore
import MapleLibraryUI
import MapleTheme
import OSLog
import SwiftUI

#if os(iOS)
  import UIKit
#endif

private let appShellLog = Logger(subsystem: "app.justmaple.aperture", category: "appshell")

// MARK: - AppShell

struct AppShell: View {
  // NOTE: several `@State` properties below dropped `private` to
  // default-internal so the sibling action extensions
  // (`AppShell+FolderActions.swift` / `+PhotoKitActions.swift`) can read and write them. The widened set
  // is the minimum required by those extensions — properties used only
  // by `body` / layout code stay `private`.
  @State var browseVM = BrowseViewModel()
  @State var sessions: [AssetRef.ID: EditSession] = [:]
  @State var browseSessionBuffer = BrowseSessionBuffer<AssetRef.ID, EditSession>()
  @State var agentBrowseAdapter = AppShellBrowseAdapter()
  /// Scene activation hook (#1769, iOS): Metal discards presents issued
  /// while the app is backgrounded, so a GPU-live canvas backgrounded
  /// mid-present can come back torn with nothing scheduled to repaint it.
  /// On `.active` we ask the active editor session for one re-present.
  @Environment(\.scenePhase) var scenePhase
  #if os(macOS)
    @Environment(\.openSettings) var openSettings
  #endif
  // Held in @State (not constructed inside the .sheet content closure) so a
  // re-render of AppShell while the sheet is open cannot rebuild the view model
  // and discard the user's in-progress edits. nil = sheet closed.
  #if os(macOS)
    @State var nativeExportSelection: NativeExportRecipeSelection?
  #endif
  @State var batchMetadataVM: BatchMetadataViewModel?
  /// Batch rename sheet (#2641). Same "held in @State, not built inside
  /// the sheet closure" reasoning as `batchMetadataVM` above.
  @State var batchRenameVM: BatchRenameViewModel?
  /// App-level copy/paste/sync-adjustments clipboard (#944). Held here
  /// (not created per-BrowseGrid-render) so it survives navigating in and
  /// out of Browse / the editor for the lifetime of the app session —
  /// matches the ticket's "session-scoped" contract.
  @State var adjustmentClipboard = AdjustmentClipboard()
  /// Pending request to show Settings, optionally on one page (#1241, #6093).
  @State var settingsRequest: SettingsRequest?
  @State var columnVisibility: NavigationSplitViewVisibility = .all
  /// Whether the S5 editor's right-hand Info inspector is shown on the
  /// Mac/iPad pane shell. The editor's `(i)` button toggles this (#875
  /// item 2). Defaults to `true` so the inspector is visible on entry
  /// (matching the prior always-visible detail column). Uses
  /// `.inspector(isPresented:)` rather than a column-count swap so the
  /// `EditorSessionHost`'s `@State` (armed tool / fine-mode, #816)
  /// survives a toggle — swapping the NavigationSplitView column count
  /// changes the content subtree's identity and would reset it.
  @State var editorDetailVisible = true
  @State var showFilePicker = false
  /// Bumped after the user grants PhotoKit access from the permission
  /// panel. `LibrarySidebar` skips all PhotoKit work while the user is
  /// undecided — even registering a change observer prompts (#2454) — and
  /// PhotoKit publishes no authorization change, so this counter is what
  /// tells the sidebar it may now read the library.
  @State var photosAuthGeneration = 0

  // Sidebar selection (single active row across the whole tree).
  @State var librarySelection: LibrarySelection = .none

  #if os(iOS)
    @State var browseBackTarget: String?
  #endif

  // Sheet state.
  @State var showSMBSheet = false
  // Dynamic toolbar title — reflects the last-loaded source/filter.
  @State var libraryTitle: String = "All"

  // Browse vs editor mode. Default to browse. `Mode` is internal (was
  // `private`) so the action extensions can write it after a source
  // load completes.
  //
  //   • `.preview` — the fast static `PreviewView` (Fast Preview §1). The
  //     default target of a grid tap on the Mac/iPad pane shell: a
  //     cached-JPEG surface with a Flag/Edit/Info bar + filmstrip that
  //     mounts NO render pipeline (no EditSession render, no GPU/CPU canvas,
  //     no zoom controller). Edit flips to `.editing`; back returns to
  //     `.browse`. The iPhone shell doesn't use this — it pushes
  //     `PreviewDestination` onto its Library-tab NavigationStack instead.
  //   • `.editing` — the S5 `EditorView` (group tabs + tool pills). The
  //     Mac/iPad pane shell flips to this when the user opens an image
  //     (#815). The pane shell has no NavigationStack, so the editor
  //     mounts in the center column rather than being pushed.
  //   • `.panoramaMerge` — the PanoMergeView (M2, #1236). Presented as a
  //     modal sheet on both Mac/iPad and iPhone via `.sheet(isPresented:)`.
  //     Cancel/Done dismisses the sheet and returns to `.browse`.
  //
  // The legacy `.fullImage` case (the `FullImageView` zoom/pan loupe) was
  // retired in #1807 once Preview + the S5 editor covered every path that
  // used to reach it — the iPhone shell pushes the editor onto the Library
  // tab's NavigationStack instead of flipping `mode` (#791/#809), and the
  // UITest visual-harness fast path (AppShell+UITestFixture) already keyed
  // on `.editing`, not `.fullImage`.
  enum Mode { case browse, preview, editing, panoramaMerge }
  @State var mode: Mode = .browse

  /// PanoMergeSession drives the panorama merge view. Created when the
  /// user hits "Merge to panorama…" and torn down (session reset) on
  /// cancel or navigation away. Uses RustPanoStitcher (M4, #1234) so the
  /// real FFI stitch runs; MockPanoStitcher is retained for unit tests only.
  @State var panoMergeSession = PanoMergeSession(stitcher: RustPanoStitcher())

  /// True when an image surface is open (`.preview` or `.editing`) — i.e.
  /// the center column is showing an image, not the browse grid. The
  /// Mac/iPad three-column layout and the navigation title key off "is an
  /// image open?", which both answer yes to. (Back/export affordances now
  /// live inside Preview/Editor, not the window toolbar.)
  var isImageOpen: Bool { mode == .preview || mode == .editing }

  /// Mode to enter when the user opens an image from the grid. Fast Preview
  /// §1: every pane-shell open now lands on the fast static `.preview`
  /// surface (the editor is reached only from Preview's Edit button). The
  /// iPhone shell doesn't consume this — it pushes `PreviewDestination` onto
  /// its Library-tab NavigationStack — so the pane shell is the only reader,
  /// but the value is idiom-independent per the design ("resolves to
  /// `.preview` on all idioms").
  var imageOpenMode: Mode { .preview }

  // BrowseGrid layout — fill (cropped square cover) vs fit (letterboxed).
  // Session-scoped only; no UserDefaults persistence by design (see the
  // toolbar button below).
  @State var browseDisplayMode: GridDisplayMode = .fill

  /// Observable singleton that captures incoming `maple://` URLs at
  /// the `MapleApp` scene level. SwiftUI's `.onChange(of:)` only
  /// re-evaluates an `@Observable` property when SOME view in the
  /// body actually reads it during render, so the binding here is
  /// load-bearing — without it the warm-launch path (a second
  /// `.onOpenURL` after the app is up) would never fire `consume()`.
  /// Spec: docs/design/responsive-program/deep-links.md §2.
  @State private var deepLinkRouter = DeepLinkRouter.shared
  @State private var documentOpenRouter = DocumentOpenRouter.shared

  // URL observers can fire while startup is suspended. Leave their pending
  // destinations queued while the initial source-restore call is suspended.
  @State var hasRestoredInitialSource = false
  /// This window's cold-start restore: what a user pick or an opened file cancels, and
  /// what an image deep link waits for. One per window, so windows never cancel each other's.
  @State var restoreHandle = SourceRestoreHandle()

  /// Same idiom as the two routers above: `MapleApp`'s process-level
  /// memory-pressure observer can't reach `sessions` directly (plain
  /// `@State`, no static handle), so it bumps this singleton and we react
  /// via `.onChange(of:)`. See `MemoryPressureSignal`'s header doc (#2037).
  @State private var memoryPressureSignal = MemoryPressureSignal.shared

  #if os(iOS)

    /// iPhone drawer snapped state. `dragOffset` (the in-flight finger
    /// translation) lives inside `AppShellIPhoneDrawer` as private
    /// `@State` — only the snapped flag crosses the boundary, since the
    /// hamburger button in `iPhoneMain` writes it directly.
    @State var isDrawerOpen: Bool = false
    @Environment(\.accessibilityReduceMotion) var reduceMotion

    /// The iPhone Library tab's NavigationStack path (Fast Preview §1).
    /// Hoisted here from `PhoneTabShell` (and passed back down as a binding)
    /// so the non-tap image-open paths — deep link + document open, which run
    /// in `AppShell` extensions and can't reach `PhoneTabShell`'s private
    /// state — can push `.preview(asset)` onto the SAME stack a grid tap uses,
    /// instead of the pane-shell `mode` flip that the iPhone shell doesn't
    /// render. Default-internal (not `private`) so `openEditor` /
    /// `consumePendingDeepLink` / `consumePendingOpenedDocument` can append.
    @State var libraryPath: [LibraryDestination] = []
    /// The folder stack's root level while a subfolder is pushed (#5674).
    @State var phoneFolderRoot: PhoneFolderRoot?
    @State var phoneBatchExport: PhoneBatchExportRequest?
    @State var phoneMoveRequest: PhoneAssetMoveRequest?
  #endif

  // The root bookmark for the currently-open folder tree — used to claim
  // security scope when the user clicks a sub-folder cell inside the grid.
  @State var currentRootBookmark: Data?

  // Active security scope for the current browse session. macOS sandbox
  // requires a scope-backed URL (resolved from a bookmark) to be "accessing"
  // for descendant reads to succeed. Detached render tasks outlive the call
  // that started them, so we hold the scope open for the whole time the
  // library is on this folder. `claimScope(for:)` releases the previous
  // claim and establishes a new one; release happens implicitly when the
  // next claim comes in or when `releaseScope()` is called on app exit.
  @State var activeScopeURL: URL?

  /// True while an OS file/folder drag hovers the window (#2649) — drives
  /// a highlight so the drop target is visible before release, mirroring
  /// the sidebar's asset-drop `isDropTargeted` convention.
  @State var isWindowDropTargeted = false

  /// Single-flights the whole drop-to-mount flow (#2649 review finding
  /// I2): SwiftUI's `.dropDestination` action closure can fire twice for
  /// one physical drag-release, and the flow now awaits an async folder-
  /// access confirmation panel (`confirmParentFolderAccess`) — without
  /// this guard two overlapping drops could each present their own panel
  /// or interleave mount state.
  @State var isProcessingWindowDrop = false
  /// iOS/iPadOS half of `confirmParentFolderAccess` (#2649): macOS uses
  /// `NSOpenPanel` directly (no SwiftUI state needed); iOS has no
  /// AppKit-equivalent seedable panel, so it bridges through this
  /// `.fileImporter` + a suspended continuation instead.
  @State var showDropConfirmationPicker = false
  @State var dropConfirmationContinuation: CheckedContinuation<URL?, Never>?

  /// Bumped by `AppShell+FolderContextMenu` after a New Folder / Rename /
  /// Move to Trash action commits. `LibrarySidebar`'s tree rows watch this
  /// (mirrors `photosAuthGeneration`, #2454) to re-enumerate their
  /// children — the sidebar has no filesystem watcher of its own, so
  /// without an explicit nudge a folder created or renamed from the
  /// context menu wouldn't appear until the user manually collapsed and
  /// re-expanded the row (#2645).
  @State var folderRefreshGeneration: Int = 0
  /// "Move Folder to…" (#2847): idle → preparing (spinner sheet while the tree
  /// is walked) → ready (the picker). See `FolderMove+VM.swift`, `FolderMoveSheets.swift`.
  @State var folderMove = FolderMoveVM()

  /// Inline single-asset rename (#2638). The asset id currently showing an
  /// editable filename field (Info panel / Enter-key entry point) — `nil`
  /// means no rename is in progress. See `AppShell+AssetRename.swift`.
  @State var renamingAssetID: AssetRef.ID?
  /// Set when the last rename commit failed; surfaced inline next to the
  /// field, never as a generic alert. Cleared on the next `begin`/`commit`.
  @State var renameError: String?

  /// Drag assets onto the source tree (#2646). See
  /// `AppShell+AssetDrop.swift`. `assetDropTask` guards against two
  /// overlapping drops interleaving collision prompts; `nil` when no
  /// drop is running. `assetDropCollisionPrompt` drives
  /// `AssetDropCollisionSheet`; `assetDropResults` drives the
  /// end-of-batch report, shown only when something was skipped or
  /// failed.
  @State var assetDropTask: Task<Void, Never>?
  @State var assetDropCollisionPrompt: AssetDropCollisionPrompt?
  /// Set alongside `assetDropCollisionPrompt` (same
  /// `AssetDropCollisionResolver` instance the prompt itself carries) so
  /// the sheet's `onDismiss` can still resolve an implicit dismissal
  /// after `assetDropCollisionPrompt` has already gone `nil` — see
  /// `AssetDropSheets.swift`.
  @State var assetDropCollisionResolver: AssetDropCollisionResolver?
  @State var assetDropResults: [AssetDropItemResult]?

  /// Grid Delete key / "Move to Trash" context menu (#2653). See
  /// `AppShell+Trash.swift`. Same shape as the asset-drop state above:
  /// `assetTrashTask` guards against overlapping batches, `assetTrashResults`
  /// drives the end-of-batch report (shown only on failure or a
  /// mixed-destination batch).
  @State var assetTrashTask: Task<Void, Never>?
  @State var assetTrashResults: [AssetTrashItemResult]?
  /// In-app Trash browser (#2653) — `.maple/trash`-backed sources
  /// (iOS/iPadOS Filesystem, SMB). `nil` when not shown; set by
  /// the toolbar's "Trash" button for the current source.
  @State var trashBrowserContext: TrashBrowserContext?
  /// Throwaway connection backing the Trash browser when `trashBrowserContext`
  /// is `.smb` — independent of `browseVM.currentSource` so browsing an
  /// SMB share's trash doesn't disturb whatever the grid is currently
  /// showing. Torn down when the sheet dismisses.
  @State var trashBrowserSMBSource: SMBSource?

  /// `nil` on macOS (Filesystem sources use the real OS Trash — see
  /// `AppShell+Trash.swift`'s file header); wires the in-app Trash
  /// browser on iOS/iPadOS. A computed property (not an inline `#if`
  /// inside the `AppShellSidebar(...)` call) — conditional compilation
  /// around a single labeled call argument doesn't parse cleanly mixed
  /// with the surrounding unconditional arguments.
  var showLocalTrashHandler: ((URL, Data, String) -> Void)? {
    #if os(iOS)
      return { url, rootBookmark, displayName in
        trashBrowserContext = .local(
          libraryRoot: url, rootBookmark: rootBookmark, displayName: displayName)
      }
    #else
      return nil
    #endif
  }

  var selectedSession: EditSession? {
    browseVM.selectedID.flatMap { sessions[$0] }
  }

  /// iPad Browse puts the page name, filters and controls on one floating
  /// row (#5435); the Mac keeps its window toolbar.
  var browseHeaderModel: BrowseHeaderModel? {
    #if os(iOS)
      let isSidebarVisible = columnVisibility == .all || columnVisibility == .doubleColumn
      return BrowseHeaderModel(
        title: libraryTitle,
        displayMode: $browseDisplayMode,
        onBack: browseParentFolderAction,
        isSidebarVisible: isSidebarVisible,
        onSettings: { showAppSettings() },
        onToggleSidebar: {
          withAnimation { columnVisibility = isSidebarVisible ? .detailOnly : .all }
        }
      )
    #else
      return BrowseHeaderModel(
        title: libraryTitle,
        displayMode: $browseDisplayMode,
        onBack: nil,
        isSidebarVisible: columnVisibility != .detailOnly,
        onSettings: { showAppSettings() },
        onToggleSidebar: nil
      )
    #endif
  }

  /// Export recipes is macOS-only; the selection bar hides it elsewhere (#5435).
  var browseExportRecipesAction: (() -> Void)? {
    #if os(macOS)
      { openNativeExportRecipes() }
    #else
      nil
    #endif
  }

  #if os(macOS)
    private func openNativeExportRecipes() {
      let assets = browseVM.selectedAssets(sessions: sessions)
      for asset in assets { ensureSession(for: asset) }
      nativeExportSelection = NativeExportRecipeSelection(
        assets: assets,
        sessions: sessions.filter { entry in assets.contains(where: { $0.id == entry.key }) })
    }
  #endif

  var body: some View {
    Group {
      // Shell selection goes through `MapleShellKind.current`
      // (responsive-program S0a, #581). Direct `UIDevice.userInterfaceIdiom`
      // calls are forbidden elsewhere — grep should show zero hits outside
      // MapleCore/Layout/MapleLayout.swift. `phoneTabShell` is `#if os(iOS)`
      // only (it's the iPhone tab-bar shell from S1a, #597), so the macOS
      // branch never references it and always renders the pane shell directly.
      #if os(iOS)
        if MapleShellKind.current == .phoneTab {
          // iPhone idiom → bottom-tab shell (Library / Settings),
          // each tab a NavigationStack. Always phone-tier; no
          // GeometryReader needed (width is implicitly <768pt).
          phoneTabShell
            .environment(\.mapleLayout, .phone)
        } else {
          paneShellWithLayout
        }
      #else
        paneShellWithLayout
      #endif
    }
    .environment(\.batchAdjustmentLibrary, batchAdjustmentLibrary)
    // Info pane's clickable file-path row → open the asset's containing
    // folder in browse (#2518). Re-injected across the iPhone info sheet.
    .environment(
      \.revealFolderAction,
      RevealFolderAction { asset in
        revealContainingFolder(of: asset)
      }
    )
    // Inline single-asset rename (#2638). Re-injected across the iPhone
    // info sheet + PreviewView's inspector/sheet/popover (see
    // AssetRenameAction.swift's doc comment for why).
    .environment(
      \.assetRename,
      AssetRenameContext(
        renamingAssetID: renamingAssetID,
        errorText: renameError,
        unsupportedReason: { asset in renameUnsupportedReason(for: asset) },
        begin: { asset in beginRename(for: asset) },
        cancel: { cancelRename() },
        commit: { asset, newFilename in commitRename(asset: asset, to: newFilename) }
      )
    )
    .preferredColorScheme(.dark)
    .onReceive(NotificationCenter.default.publisher(for: RawJpegStackPreference.didChange)) { _ in
      reloadForRawJpegStackChange()
    }
    .fileImporter(
      isPresented: $showFilePicker,
      allowedContentTypes: [.folder]
    ) { result in
      if case .success(let url) = result {
        loadFolder(url: url)
      }
    }
    // iOS/iPadOS half of the drop-to-mount folder-access confirmation
    // (#2649) — see `confirmParentFolderAccess` in
    // `AppShell+FolderDrop.swift`. macOS never sets
    // `showDropConfirmationPicker` (it uses `NSOpenPanel` directly), so
    // this modifier is inert there. Resolution goes through
    // `resolveDropConfirmation(_:)` — see its doc comment for why both
    // this AND the `.onChange` fallback below call it unconditionally
    // rather than each racing to touch `dropConfirmationContinuation`
    // directly (review findings on #2756: same continuation-race class
    // `AssetDropCollisionResolver` exists to close).
    // Explicit `Result<URL, Error>` closure-parameter annotation — this
    // is load-bearing, not stylistic. `.fileImporter` has two same-arity
    // overloads (single `Result<URL, Error>` vs
    // `allowsMultipleSelection:`'s `Result<[URL], Error>`), and without
    // an explicit annotation the closure `{ result in … }` type-checked
    // to a DIFFERENT overload on macOS than on iOS/iPadOS for this exact
    // unconditional call site (macOS: `URL`; iOS: `[URL]`) — a genuine
    // per-platform overload-resolution divergence, not a guess, found by
    // building both platforms. Annotating forces the single-URL overload
    // deterministically on both.
    .fileImporter(
      isPresented: $showDropConfirmationPicker,
      allowedContentTypes: [.folder]
    ) { (result: Result<URL, Error>) in
      resolveDropConfirmation(try? result.get())
    }
    // Safety net for cancel: `.fileImporter`'s completion handler is not
    // reliably invoked when the user dismisses without picking anything
    // — observed SwiftUI behavior, not documented — so a pending
    // continuation could otherwise hang the drop flow forever without
    // this. Deferred by one run-loop turn via `Task`: SwiftUI fires
    // this `.onChange` and the `.fileImporter` success closure above
    // from the SAME dismissal event in an order this framework does
    // not document, so a real pick's completion closure — already
    // scheduled on the main run loop by the same dismissal — gets a
    // chance to resolve first during the yield; `resolveDropConfirmation`'s
    // single consume-point guard then makes THIS call a no-op instead
    // of clobbering a successful pick with a false cancellation.
    .onChange(of: showDropConfirmationPicker) { _, isPresented in
      guard !isPresented else { return }
      Task { @MainActor in
        resolveDropConfirmation(nil)
      }
    }
    .sheet(isPresented: $showSMBSheet) {
      SMBPickerSheet(
        onConnect: { creds in
          showSMBSheet = false
          connectSMB(credentials: creds)
        }, onCancel: { showSMBSheet = false })
    }
    .task { await PanoContinuedProcessing.shared.observe(panoMergeSession) }
    .task {
      LaunchTimeline.shared.mark(.shellAppeared)
      StallWatchdog.shared.setActivity("\(mode)")
      configureAgentBrowseAdapter()
      guard !hasRestoredInitialSource else { return }
      if await runGridScrollMeasurementIfRequested() { return }
      // UITest harness fast path lives in AppShell+UITestFixture
      // (#if DEBUG). Returns true if a fixture URL was consumed —
      // we then skip restoreLastSource() so the harness gets a
      // known empty starting state.
      #if DEBUG
        if await loadDesignAuditStateIfPresent() {
          hasRestoredInitialSource = true
          return
        }
        if await loadUITestFixtureIfPresent() {
          guard !Task.isCancelled else { return }
          hasRestoredInitialSource = true
          consumePendingDeepLink()
          consumePendingOpenedDocument()
          return
        }
      #endif
      // Restore last-used source on cold start.
      await restoreLastSource()
      LaunchTimeline.shared.mark(.folderRestored)
      guard !Task.isCancelled else { return }
      hasRestoredInitialSource = true
      // Cold-start deep link wins over the restored source. The
      // URL was captured by `.onOpenURL` at `MapleApp` level
      // before this `.task` ran; consume now that the restored
      // selection has settled so the navigation lands on the
      // deep-link destination, not the restored grid.
      // Implementation: AppShell+DeepLink.swift.
      consumePendingDeepLink()
      // Cold-start opened document ("Open With Maple" / `open -a`) —
      // captured by `.onOpenURL` before this `.task` ran. Consumed after
      // restore so the opened file lands as the active editor session.
      // Implementation: AppShell+DocumentOpen.swift (#1589).
      consumePendingOpenedDocument()
      // 30-day `.maple/trash` auto-purge (#2653) — debounced to at
      // most once per 24h, mirroring the PhotoKit orphan sweeper's
      // launch-time cadence (`docs/spec/08-io.md` § "Deletion sweep").
      // Implementation: AppShell+Trash.swift.
      sweepExpiredMapleTrashIfDue()
    }
    // Warm-launch delivery. An `.onOpenURL` while the app is
    // already foregrounded sets `pendingDestination`; we observe
    // via the `@State`-bound singleton so SwiftUI registers the
    // dependency and re-evaluates `.onChange(of:)` on each write.
    // Spec §2.
    .onChange(of: deepLinkRouter.pendingDestination) { _, newValue in
      guard newValue != nil else { return }
      consumePendingDeepLink()
    }
    // Warm-launch opened document — an `.onOpenURL` file delivery while the
    // app is foregrounded sets `pendingFileURL`; observe it (the
    // `@State`-bound singleton registers the dependency) and open the file.
    // #1589.
    .onChange(of: documentOpenRouter.pendingFileURL) { _, newValue in
      guard newValue != nil else { return }
      consumePendingOpenedDocument()
    }
    // System memory pressure (#2037): free every INACTIVE session's
    // decoded/tile/GPU buffers. The active session is untouched — see
    // `releaseTransientMemoryForInactiveSessions()`.
    .onChange(of: memoryPressureSignal.pressureEventCount) { _, _ in
      releaseTransientMemoryForInactiveSessions()
      panoMergeSession.handleMemoryPressure()
    }
    .onDisappear {
      if AgentEditService.shared.browseDelegate === agentBrowseAdapter {
        AgentEditService.shared.browseDelegate = nil
      }
      agentBrowseAdapter.disconnect()
    }
  }

}
