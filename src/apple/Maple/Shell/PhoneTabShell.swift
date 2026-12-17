import MapleLibraryUI
import MapleTheme

// PhoneTabShell.swift — top-level iPhone shell for the responsive
// program (S1a, #597). Hosts a `TabView` with NavigationStack tabs
// (Library / Settings) so each tab preserves its own push depth and the
// bottom tab bar stays put while drilling down.
//
// AppShell.body dispatches between this shell and the Mac/iPad pane
// shell via `MapleShellKind.current == .phoneTab`. The active tab lives in
// `@AppStorage("cm.tab.shell")` so deep links can switch it from outside the
// view; `MapleApp.init` resets it to Library on every launch (#4433).
// We deliberately introduce `cm.tab.shell` (not the original `cm.tab`)
// to keep the phone shell's tab key separate from any future Detail-
// panel tab key collision — see Risk §6.1 in the S1 spec. Today the
// codebase has zero `@AppStorage("cm.tab")` use, so this is forward-
// compatible only.
//
// S2 (#623) swaps the center column for the responsive `LibraryGrid`
// (chosen by AppShellCenterColumn based on the layout env), and the
// `PhoneLibraryStub` wrapper has been renamed `PhoneLibraryView` now
// that the stub text is gone. #4253 unifies Settings into one responsive
// page across macOS and iOS (SettingsView).

#if os(iOS)

  import SwiftUI
  import MapleCore
  import UIKit

  struct PhoneTabShell<SidebarContent: View, ToolbarContentT: ToolbarContent>: View {
    /// The selected tab, shared with deep-link handlers that switch it.
    /// Reset to `"library"` at launch (see file header).
    @AppStorage("cm.tab.shell") private var activeTab: String = "library"

    /// Library tab navigation stack. A Library cell tap appends
    /// `.preview(asset)` here, which the tab's `NavigationStack(path:)` pushes
    /// and `PhoneLibraryView`'s `.navigationDestination(for:
    /// LibraryDestination.self)` resolves — `.preview` → the fast Preview
    /// surface, `.edit` → `EditorDestination → EditorView` (Fast Preview §1;
    /// S5 #625/#791). Each destination's back button calls `dismiss()`, which
    /// pops this path. A typed `[LibraryDestination]` (Hashable) keeps push/pop
    /// trivial vs. a type-erased `NavigationPath`. Owned by `AppShell` (bound
    /// in) so the deep-link / document-open image-open paths can push onto the
    /// same stack a grid tap uses.
    @Binding var libraryPath: [LibraryDestination]

    /// Set by `AppShell.showAppSettings`; selects the Settings tab, which
    /// clears it once it has shown the requested page.
    @Binding var settingsRequest: SettingsRequest?

    /// The photo the Preview hero is showing. Follows `libraryPath`'s
    /// `.preview` entry — the path stays the source of truth (Edit pushes
    /// on top of it, deep links seed it, the drawer gates on it); the hero
    /// is how that entry is drawn, ABOVE this tab's NavigationStack so the
    /// grid stays live beneath it and none of the stack root's toolbars is
    /// laid out under it.
    @State private var hero: PreviewHeroSubject?
    @State private var heroSeedTask: Task<Void, Never>?
    /// The tapped tile's window-space frame — where the hero grows from;
    /// nil for a deep-link push (it grows from centre).
    @State private var heroTileFrame: CGRect?
    /// Live frame of the selected tile: after paging, where the close lands.
    @State private var selectedTileFrame: CGRect?
    @State private var heroClose: PreviewHeroCloseRequest?
    /// Where the hero is; the source tile is blanked while the photo is in
    /// flight (`.opening` / `.closing`), as Photos does.
    @State private var heroPhase: PreviewHeroPhase = .opening

    @Binding var isDrawerOpen: Bool
    let mode: AppShell.Mode
    let selectedSession: EditSession?
    let libraryTitle: String

    @Binding var browseDisplayMode: GridDisplayMode
    let browseVM: BrowseViewModel
    /// The Library tab's root screen model; differs while a folder is pushed.
    let rootBrowseVM: BrowseViewModel
    @Binding var sessions: [AssetRef.ID: EditSession]
    let sessionBuffer: BrowseSessionBuffer<AssetRef.ID, EditSession>

    let sidebar: () -> SidebarContent
    let toolbarContent: () -> ToolbarContentT

    let onGrantPhotosAccess: () -> Void
    let onNavigateFolder: (URL) -> Void
    let onOpenEditor: (AssetRef) -> Void
    let onPrimeSession: (AssetRef) async -> Void
    let onPrimeVisibleCell: (AssetRef) async -> Void
    let onReadGridFilterMetadata: @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata
    /// Synchronous source-aware session factory (`AppShell.browseSession`)
    /// for the editor's unprimed fallback (#4712).
    let makeEditSession: (AssetRef) -> EditSession
    let onFullImageFallback: () -> Void
    /// M2: triggers panorama merge view when the user taps "Merge to Panorama…".
    var onMergePanorama: (() -> Void)? = nil
    /// M4: triggers batch metadata editor when the user taps "Edit Metadata…".
    var onEditMetadata: (() -> Void)? = nil
    /// #2641: triggers the batch rename sheet when the user taps "Batch Rename…".
    var onBatchRename: (() -> Void)? = nil
    /// #2653: Delete key / "Move to Trash" context-menu item, forwarded
    /// through to BrowseGrid via PhoneLibraryView / AppShellIPhoneShell.
    var onTrashAssets: (([AssetRef.ID]) -> Void)? = nil
    var onExport: (([AssetRef]) -> Void)? = nil
    var onMove: (([AssetRef.ID]) -> Void)? = nil
    /// #944: app-level copy/paste/sync-adjustments clipboard, forwarded
    /// through to BrowseGrid via PhoneLibraryView / AppShellIPhoneShell.
    var clipboard: AdjustmentClipboard? = nil

    /// The only values a `Tab(..., value:)` below declares. #2886 review: a
    /// device that persisted `"map"` in `@AppStorage` while the now-removed
    /// Map tab (#2878) existed would otherwise restore to a selection no
    /// `Tab` matches — `TabView` shows no selected tab, and the drawer
    /// `mode:` below (which treats any non-"library" value as `.preview`)
    /// would also misfire. `normalizeActiveTabIfNeeded()` resets that case.
    private static var validTabs: Set<String> {
      ["library", "settings"]
    }

    var body: some View {
      // The LIBRARY drawer wraps the whole tab view so it overlays the
      // footer tab bar AND the per-tab top bars at full device height
      // (#692). The Library tab's hamburger writes `isDrawerOpen`; the
      // drawer reads it, slides over everything, and dims the tab view.
      AppShellIPhoneDrawer(
        isDrawerOpen: $isDrawerOpen,
        // The drawer owns the edge swipe only at the root. Deeper screens
        // leave it to NavigationStack, producing Edit → Preview → Browse.
        mode: activeTab == "library" && libraryPath.isEmpty ? .browse : .preview,
        mainContent: { tabView },
        sidebarContent: sidebar
      )
      .onAppear { normalizeActiveTabIfNeeded() }
      .onChange(of: settingsRequest) { _, request in
        guard let request else { return }
        activeTab = "settings"
        if request.tab == nil { settingsRequest = nil }
      }
    }

    private func normalizeActiveTabIfNeeded() {
      guard !Self.validTabs.contains(activeTab) else { return }
      activeTab = "library"
    }

    private var tabView: some View {
      TabView(selection: $activeTab) {
        Tab("Library", systemImage: "photo.on.rectangle.angled", value: "library") {
          // The stack pushes everything in `libraryPath` EXCEPT
          // `.preview`: Preview is drawn by `PhoneLibraryView`'s hero
          // overlay with the grid live beneath it (a pushed destination
          // would cover the grid), while `libraryPath` keeps the
          // `.preview` entry as the source of truth — Edit pushes on top
          // of it, deep links seed it, the drawer gates on it.
          NavigationStack(path: pushedLibraryPath) {
            PhoneLibraryView(
              isDrawerOpen: $isDrawerOpen,
              mode: mode,
              selectedSession: selectedSession,
              libraryTitle: libraryTitle,
              browseDisplayMode: $browseDisplayMode,
              browseVM: rootBrowseVM,
              activeBrowseVM: browseVM,
              sessions: $sessions,
              sessionBuffer: sessionBuffer,
              libraryPath: $libraryPath,
              toolbarContent: toolbarContent,
              onGrantPhotosAccess: onGrantPhotosAccess,
              onNavigateFolder: onNavigateFolder,
              // Phone Library tap pushes the fast Preview surface onto
              // THIS tab's NavigationStack (Fast Preview §1) — NOT the
              // editor directly. Preview's Edit button pushes `.edit`
              // from inside PhoneLibraryView's resolved destination. The
              // tab bar is hidden on push (#791). The AppShell-provided
              // `onOpenEditor` (mode flip) stays in use by the
              // tablet/desktop pane shell, which has no NavigationStack.
              onOpenEditor: { pushPreview($0) },
              onOpenTile: { asset, frame in pushPreview(asset, tileFrame: frame) },
              onSelectedTileFrameChange: { selectedTileFrame = $0 },
              hiddenTileID: hero == nil || heroPhase == .open ? nil : hero?.asset.id,
              onPrimeSession: onPrimeSession,
              onPrimeVisibleCell: onPrimeVisibleCell,
              onReadGridFilterMetadata: onReadGridFilterMetadata,
              makeEditSession: makeEditSession,
              onFullImageFallback: onFullImageFallback,
              onMergePanorama: onMergePanorama,
              onEditMetadata: onEditMetadata,
              onBatchRename: onBatchRename,
              onTrashAssets: onTrashAssets,
              onExport: onExport,
              onMove: onMove,
              clipboard: clipboard
            )
          }
          .toolbar(presentsPreviewHero ? .hidden : .visible, for: .navigationBar)
          .background(PhoneTabReselectInterceptor(onReselect: openDrawerOnLibraryReselect))
          // PreviewHero is drawn above the live grid. Keep the grid mounted
          // for its close transition, but never expose its controls behind
          // the preview to VoiceOver or UI automation.
          .accessibilityHidden(presentsPreviewHero)
          .overlay {
            if let hero {
              PreviewHero(
                subject: hero,
                tileFrame: selectedTileFrame ?? heroTileFrame,
                tileCornerRadius: ThumbnailImage.cornerRadius,
                content: { previewContent(for: hero.asset) },
                onClosed: {
                  // Show the tile again in the same frame the
                  // still disappears — no blank tile between.
                  heroPhase = .open
                  self.hero = nil
                  heroClose = nil
                  popPreview()
                },
                closeRequest: $heroClose,
                onPhaseChange: { heroPhase = $0 }
              )
              // `PreviewHero` is an overlay above the NavigationStack. Keep
              // it mounted so its state survives Editor -> Preview back, but
              // hide it and release hit testing while the editor is pushed;
              // otherwise it paints over the editor and swallows every tap.
              .opacity(presentsPreviewHero ? 1 : 0)
              .allowsHitTesting(presentsPreviewHero)
              .accessibilityHidden(!presentsPreviewHero)
              .environment(\.previewCanvasIsCovered, !presentsPreviewHero)
              .zIndex(1)
            }
          }
          // The tab bar hides for the whole life of the hero (the
          // `.edit` destination hides it itself once pushed on top).
          .toolbar(hero == nil ? .visible : .hidden, for: .tabBar)
          .onChange(of: previewEntry, initial: true) { _, entry in
            // Follow the path: a new `.preview` entry opens the hero;
            // the entry going away (back from a popped editor, a
            // reset) drops it.
            guard let entry else {
              heroSeedTask?.cancel()
              hero = nil
              heroClose = nil
              return
            }
            guard hero?.asset.id != entry.id else { return }
            selectedTileFrame = nil
            if hero == nil { heroPhase = .opening }
            showHero(for: entry, fallback: nil)
          }
        }

        Tab("Settings", systemImage: "gearshape", value: "settings") {
          NavigationStack {
            SettingsView(
              initialTab: settingsRequest?.tab,
              onInitialTabApplied: { settingsRequest = nil })
          }
        }
      }
      // iOS 26 floating tab bar that minimizes on scroll.
      .tabBarMinimizeBehavior(.onScrollDown)
      .tint(MapleTokens.primary)
    }

    /// Re-tapping the selected Library tab opens the side menu and keeps the
    /// folder stack (#5674); other tabs keep UIKit's pop to root.
    private func openDrawerOnLibraryReselect() -> Bool {
      guard activeTab == "library" else { return false }
      withAnimation(.spring(response: 0.3, dampingFraction: 0.85)) { isDrawerOpen = true }
      return true
    }

    /// The `.preview` entry currently in the path, if any.
    private var previewEntry: AssetRef? {
      for case .preview(let ref) in libraryPath { return ref }
      return nil
    }

    private var presentsPreviewHero: Bool {
      LibraryDestination.presentsPreviewHero(in: libraryPath)
    }

    /// The Preview the hero shows once open.
    @ViewBuilder
    private func previewContent(for ref: AssetRef) -> some View {
      PreviewDestination(
        asset: ref,
        // The current folder's assets for the filmstrip + prev/next; a
        // deep-linked photo outside the folder degrades to `[ref]`.
        assets: browseVM.assets.contains(ref) ? browseVM.assets : [ref],
        source: browseVM.currentSource,
        sessions: $sessions,
        onClose: { heroClose = PreviewHeroCloseRequest(fromRect: nil) },
        onPullDownCommitted: { rect in heroClose = PreviewHeroCloseRequest(fromRect: rect) },
        chromeRevealed: heroPhase == .open,
        // Preview and the editor share the canvas (#5764) and the header,
        // so Edit swaps only the chrome around the photo: no stack slide.
        onEdit: { asset in
          withTransaction(\.disablesAnimations, true) { libraryPath.append(.edit(asset)) }
        },
        onSelectionChanged: { asset in
          browseVM.selectedID = asset.id
          // Follow the page so the hero's subject (and the tile it hides
          // on close) is the photo actually on screen (#4714). A sibling
          // whose thumbnail is not cached keeps the previous still rather
          // than closing on the grey 1×1 placeholder.
          showHero(for: asset, fallback: hero?.image)
          // Prime the real session the moment a lazily-built sibling
          // becomes the shown asset, so a later Edit tap reuses it
          // (idempotent, matches `onPrimeSession`'s BrowseGrid contract).
          Task { await onPrimeSession(asset) }
        }
      )
    }

    /// Keep the preview transition responsive even when the image lives on
    /// a slow mounted folder. A late seed belongs only to its current asset.
    private func showHero(for asset: AssetRef, fallback: CGImage?) {
      heroSeedTask?.cancel()
      hero = PreviewHeroSubject(asset: asset, image: fallback)
      heroSeedTask = Task {
        let key = await DevelopedImageRevision.shared.decodedKeyAsync(
          for: asset.stableID ?? asset.id.uuidString,
          source: .local(asset, source: nil), priority: .interactive)
        guard !Task.isCancelled, hero?.asset.id == asset.id,
          let image = ThumbnailDecoder.cachedImage(forKey: key)
        else { return }
        hero = PreviewHeroSubject(asset: asset, image: image)
      }
    }

    /// Remove the `.preview` entry once the hero has closed. Everything
    /// above it (an editor) is already gone by then.
    private func popPreview() {
      guard case .preview? = libraryPath.last else { return }
      withTransaction(\.disablesAnimations, true) { _ = libraryPath.removeLast() }
    }

    /// `libraryPath` without its `.preview` entry — what the Library tab's
    /// NavigationStack actually pushes. A popped editor lands back on
    /// Preview; a popped folder lands on its parent's grid.
    private var pushedLibraryPath: Binding<[LibraryDestination]> {
      Binding(
        get: {
          LibraryDestination.pushedDestinations(in: libraryPath)
        },
        set: { pushed in
          libraryPath = LibraryDestination.applyingPushedDestinations(pushed, to: libraryPath)
        }
      )
    }

    private func pushPreview(_ asset: AssetRef, tileFrame: CGRect? = nil) {
      // Preview reads only `sessions`, and nothing stages while it covers the grid.
      sessionBuffer.flush(into: &sessions)
      heroTileFrame = tileFrame
      withTransaction(\.disablesAnimations, true) { libraryPath.append(.preview(asset)) }
    }
  }

#endif
