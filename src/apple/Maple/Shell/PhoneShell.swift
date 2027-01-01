import MapleLibraryUI
import MapleTheme

// PhoneShell.swift — the iPhone's top-level shell: the library's
// NavigationStack with the sources drawer over it (#6806).
//
// There is no tab bar and no navigation bar: every folder screen carries its
// own head, and a path line at its foot whose camera opens the sources.
// Settings opens from More, as a sheet. AppShell.body picks this shell over
// the Mac/iPad pane shell via `MapleShellKind.current == .phoneTab`.

#if os(iOS)

  import SwiftUI
  import MapleCore
  import UIKit

  struct PhoneShell<SidebarContent: View>: View {
    /// The library's navigation stack. A Library cell tap appends
    /// `.preview(asset)` here, which the `NavigationStack(path:)` pushes
    /// and `PhoneLibraryView`'s `.navigationDestination(for:
    /// LibraryDestination.self)` resolves — `.preview` → the fast Preview
    /// surface, `.edit` → `EditorDestination → EditorView` (Fast Preview §1;
    /// S5 #625/#791). Each destination's back button calls `dismiss()`, which
    /// pops this path. A typed `[LibraryDestination]` (Hashable) keeps push/pop
    /// trivial vs. a type-erased `NavigationPath`. Owned by `AppShell` (bound
    /// in) so the deep-link / document-open image-open paths can push onto the
    /// same stack a grid tap uses.
    @Binding var libraryPath: [LibraryDestination]

    /// Set by `AppShell.showAppSettings`; opens the Settings sheet.
    @Binding var settingsRequest: SettingsRequest?

    /// The photo the Preview hero is showing. Follows `libraryPath`'s
    /// `.preview` entry — the path stays the source of truth (Edit pushes
    /// on top of it, deep links seed it, the drawer gates on it); the hero
    /// is how that entry is drawn, ABOVE the NavigationStack so the
    /// grid stays live beneath it.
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
    /// The head and path line of the root screen (nil) or a folder level.
    let header: (FolderLevel?) -> BrowseHeaderModel

    @Binding var browseDisplayMode: GridDisplayMode
    let browseVM: BrowseViewModel
    /// The root screen's model; differs while a folder is pushed.
    let rootBrowseVM: BrowseViewModel
    @Binding var sessions: [AssetRef.ID: EditSession]
    let sessionBuffer: BrowseSessionBuffer<AssetRef.ID, EditSession>

    let sidebar: () -> SidebarContent

    let onGrantPhotosAccess: () -> Void
    let onNavigateFolder: (URL) -> Void
    let onPrimeSession: (AssetRef) async -> Void
    let onPrimeVisibleCell: (AssetRef) async -> Void
    let onReadGridFilterMetadata: @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata
    /// Synchronous source-aware session factory (`AppShell.browseSession`)
    /// for the editor's unprimed fallback (#4712).
    let makeEditSession: (AssetRef) -> EditSession
    /// M2: triggers panorama merge view when the user taps "Merge to Panorama…".
    var onMergePanorama: (() -> Void)? = nil
    /// M4: triggers batch metadata editor when the user taps "Edit Metadata…".
    var onEditMetadata: (() -> Void)? = nil
    /// #2641: triggers the batch rename sheet when the user taps "Batch Rename…".
    var onBatchRename: (() -> Void)? = nil
    /// #2653: Delete key / "Move to Trash" context-menu item, forwarded
    /// through to BrowseGrid via PhoneLibraryView.
    var onTrashAssets: (([AssetRef.ID]) -> Void)? = nil
    var onExport: (([AssetRef]) -> Void)? = nil
    var onMove: (([AssetRef.ID]) -> Void)? = nil
    /// #944: app-level copy/paste/sync-adjustments clipboard, forwarded
    /// through to BrowseGrid via PhoneLibraryView.
    var clipboard: AdjustmentClipboard? = nil

    var body: some View {
      AppShellIPhoneDrawer(
        isDrawerOpen: $isDrawerOpen,
        // The drawer owns the edge swipe only at the root. Deeper screens
        // leave it to NavigationStack, producing Edit → Preview → Browse.
        mode: libraryPath.isEmpty ? .browse : .preview,
        mainContent: { library },
        sidebarContent: sidebar
      )
      .tint(MapleTokens.primary)
      .sheet(item: $settingsRequest) { request in
        NavigationStack {
          SettingsView(initialTab: request.tab)
            .toolbar {
              ToolbarItem(placement: .confirmationAction) {
                Button("Done") { settingsRequest = nil }
                  .accessibilityIdentifier("settings-done")
              }
            }
        }
        .tint(MapleTokens.primary)
      }
    }

    private var library: some View {
      // The stack pushes everything in `libraryPath` EXCEPT
      // `.preview`: Preview is drawn by `PhoneLibraryView`'s hero
      // overlay with the grid live beneath it (a pushed destination
      // would cover the grid), while `libraryPath` keeps the
      // `.preview` entry as the source of truth — Edit pushes on top
      // of it, deep links seed it, the drawer gates on it.
      NavigationStack(path: pushedLibraryPath) {
        PhoneLibraryView(
          header: header,
          browseDisplayMode: $browseDisplayMode,
          browseVM: rootBrowseVM,
          activeBrowseVM: browseVM,
          sessions: $sessions,
          sessionBuffer: sessionBuffer,
          libraryPath: $libraryPath,
          onGrantPhotosAccess: onGrantPhotosAccess,
          onNavigateFolder: onNavigateFolder,
          // A tap pushes the fast Preview surface (Fast Preview §1), not
          // the editor; Preview's Edit button pushes `.edit`.
          onOpenTile: { asset, frame in pushPreview(asset, tileFrame: frame) },
          // Only an open photo needs it: storing it while the grid scrolls
          // would redraw the whole screen on every frame.
          onSelectedTileFrameChange: { if previewEntry != nil { selectedTileFrame = $0 } },
          hiddenTileID: hero == nil || heroPhase == .open ? nil : hero?.asset.id,
          onPrimeSession: onPrimeSession,
          onPrimeVisibleCell: onPrimeVisibleCell,
          onReadGridFilterMetadata: onReadGridFilterMetadata,
          makeEditSession: makeEditSession,
          onMergePanorama: onMergePanorama,
          onEditMetadata: onEditMetadata,
          onBatchRename: onBatchRename,
          onTrashAssets: onTrashAssets,
          onExport: onExport,
          onMove: onMove,
          clipboard: clipboard
        )
      }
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

    /// The `.preview` entry currently in the path, if any.
    private var previewEntry: AssetRef? {
      for case .preview(let ref) in libraryPath { return ref }
      return nil
    }

    private var presentsPreviewHero: Bool {
      LibraryDestination.presentsPreviewHero(in: libraryPath)
    }

    /// The head of the folder the open photo belongs to.
    private var topHeader: BrowseHeaderModel {
      header(LibraryDestination.folderLevels(in: libraryPath).last)
    }

    /// The Preview the hero shows once open.
    @ViewBuilder
    private func previewContent(for ref: AssetRef) -> some View {
      PreviewDestination(
        asset: ref,
        // The current folder's photos, in the grid's order, for the
        // filmstrip + prev/next; a deep-linked photo outside the folder
        // degrades to `[ref]`.
        assets: browseVM.assets.contains(ref)
          ? browseVM.arrangedOrder(browseVM.assets, sessions: sessions, includingFolded: true)
          : [ref],
        source: browseVM.currentSource,
        sessions: $sessions,
        onClose: { heroClose = PreviewHeroCloseRequest(fromRect: nil) },
        folders: browseVM.folderTrail,
        folderTitle: topHeader.title,
        onOpenFolder: { topHeader.onOpenAncestor?($0) },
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

    /// `libraryPath` without its `.preview` entry — what the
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
