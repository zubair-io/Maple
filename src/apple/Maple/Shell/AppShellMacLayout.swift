// AppShellMacLayout.swift — Mac/iPad NavigationSplitView layout, lifted
// out of AppShell.swift as part of the multi-PR split tracked in #123
// (slice 4). The BrowseGrid / editor switch was
// further extracted to `AppShellCenterColumn` in slice 5 (so the
// iPhone NavigationStack and the Mac NavigationSplitView share one
// definition).
//
// What's in here:
//   • `AppShellMacLayout` — the top-level `macShell` switch (Browse vs
//     Full-image), the browse `NavigationSplitView` and the image
//     surfaces, which have no sidebar. The center column itself lives in
//     `AppShellCenterColumn.swift`.
//
// State surface (kept deliberately small): the layout struct receives a
// pre-built sidebar (`AppShellSidebar`) plus the small set of bindings
// it needs to drive the toolbar + content switch. Everything else lives
// on AppShell — this struct does not need to know about security-scope
// or sidebar callbacks.

import MapleCore
import MapleLibraryUI
import SwiftUI

#if os(iOS)
  import MapleDroneUI
#endif

struct AppShellMacLayout<SidebarContent: View, ToolbarContentT: ToolbarContent>: View {
  /// The keyboard stands on the path line, which would cover a name being typed.
  @State private var isKeyboardUp = false
  /// True iff an image is open (either Preview or the editor). Read-only —
  /// Preview and the editor own their own back affordances now (the old
  /// `AppShellToolbar` back chevron was removed with `FullImageView`). Drives
  /// the three-column (DetailPanel) layout vs the two-column browse layout.
  let isFullImage: Bool
  /// When true the center column renders the fast static `PreviewView`
  /// (Fast Preview §1) — full-bleed, with no sidebar and no inspector
  /// (Preview owns its own Flag/Info surfaces) — rather than the S5
  /// `EditorView`. Only meaningful while `isFullImage` is true.
  let usePreview: Bool
  @Binding var columnVisibility: NavigationSplitViewVisibility
  @Binding var compactColumn: NavigationSplitViewColumn
  /// Whether the S5 editor's Info inspector is shown (#875 item 2). Only
  /// meaningful when `isFullImage` is true and `usePreview` is false —
  /// drives `.inspector(isPresented:)` on the editor's center column.
  @Binding var editorDetailVisible: Bool
  let libraryTitle: String
  let selectedSession: EditSession?
  @Binding var browseDisplayMode: GridDisplayMode
  let browseVM: BrowseViewModel
  @Binding var sessions: [AssetRef.ID: EditSession]
  let sessionBuffer: BrowseSessionBuffer<AssetRef.ID, EditSession>
  /// Pre-built sidebar for the Browse split view.
  let sidebar: () -> SidebarContent
  /// Pre-built toolbar — wired to AppShell state in the parent.
  let toolbarContent: () -> ToolbarContentT

  // Center-column callbacks — these all forward into AppShell action
  // methods (see AppShell+FolderActions / AppShell+PhotoKitActions). Centralising them here keeps the layout
  // pure-presentation and lets AppShell own all state mutation.
  let onGrantPhotosAccess: () -> Void
  let onNavigateFolder: (URL) -> Void
  /// Forwarded to `AppShellCenterColumn` → `BrowseGrid` (#2779). See
  /// `AppShellCenterColumn.currentRootBookmark`'s doc comment.
  var currentRootBookmark: Data? = nil
  var onDropAssetsOnFolder: ((URL, Data, Set<AssetRef.ID>?, Bool) -> Void)? = nil
  let onOpenEditor: (AssetRef) -> Void
  let onPrimeSession: (AssetRef) async -> Void
  let onPrimeVisibleCell: (AssetRef) async -> Void
  let onReadGridFilterMetadata: @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata
  /// Recover from a vanished selection by flipping back to Browse.
  let onFullImageFallback: () -> Void
  /// S5 EditorView dismiss (back to browse) — #815.
  let onEditorDismiss: () -> Void
  /// S5 EditorView Info affordance — reveals the DetailPanel column.
  let onEditorInfo: () -> Void
  /// S5 EditorView filmstrip-rail tap — switches the edited asset in place
  /// (`mode` stays `.editing`). #3402.
  let onEditorSelectAsset: (AssetRef) -> Void
  /// Preview's Edit button — flips the pane shell to `mode = .editing`.
  /// Fast Preview §1.
  var onPreviewEdit: (AssetRef) -> Void = { _ in }
  /// Preview's back button — returns to the browse grid (`mode = .browse`).
  /// Fast Preview §1.
  var onPreviewDismiss: () -> Void = {}
  /// The path line's way from an open photo to a folder's grid.
  var onLeavePhoto: (URL?) -> Void = { _ in }
  /// M2: called when the user taps "Merge to Panorama…" from BrowseGrid
  /// (forwarded from AppShellCenterColumn → BrowseGrid → More).
  var onMergePanorama: (() -> Void)? = nil
  /// M4: called when the user taps "Edit Metadata…" from BrowseGrid
  /// (forwarded from AppShellCenterColumn → BrowseGrid → More).
  var onEditMetadata: (() -> Void)? = nil
  /// #2641: called when the user taps "Batch Rename…" from BrowseGrid
  /// (forwarded from AppShellCenterColumn → BrowseGrid → More).
  var onBatchRename: (() -> Void)? = nil
  /// #5435: macOS "Export with Recipe…" from the BrowseGrid selection bar.
  var onExportRecipes: (() -> Void)? = nil
  /// iPad: exports the checked photos.
  var onExport: (([AssetRef]) -> Void)? = nil
  /// iPad: asks where to move the checked photos.
  var onMove: (([AssetRef.ID]) -> Void)? = nil
  /// The folder head and path line (#6791), which also own the sidebar toggle.
  var browseHeader: BrowseHeaderModel? = nil
  /// #2653: Delete key / "Move to Trash" context-menu item, forwarded
  /// through to BrowseGrid.
  var onTrashAssets: (([AssetRef.ID]) -> Void)? = nil
  /// #944: app-level copy/paste/sync-adjustments clipboard, forwarded
  /// through to BrowseGrid.
  var clipboard: AdjustmentClipboard? = nil

  var body: some View {
    content
      #if os(macOS)
        .overlay(alignment: .bottomTrailing) {
          AssetCopyProgressCard(clipboard: AssetFileClipboard.shared)
        }
      #endif
  }

  @ViewBuilder
  private var content: some View {
    // In Browse mode the detail panel is suppressed entirely — the
    // explorer grid takes the full content area. In Full-image mode
    // the panel comes back as the third column for Develop + Info.
    // We switch the NavigationSplitView column count rather than
    // collapsing the detail to zero width, because SwiftUI still
    // reserves space for an empty detail column.
    if isFullImage {
      fullImage
    } else {
      browse
    }
  }

  @ViewBuilder
  private var fullImage: some View {
    if usePreview {
      previewFullImage
    } else {
      editorFullImage
    }
  }

  /// Fast Preview pane shell (Fast Preview §1): the full-bleed `PreviewView`
  /// alone. It has no sources sidebar, not even a hidden one, because a
  /// hidden split-view sidebar still slides in on iPad from a left-edge
  /// swipe, right where the filmstrip sits. Preview owns its own Flag
  /// popover and Info panel.
  private var previewFullImage: some View {
    NavigationStack {
      centerColumn
        // Preview ships its own 44pt header (back + filename), so
        // suppress the navigation title to avoid a duplicate.
        .navigationTitle("")
        .toolbar { toolbarContent() }
    }
  }

  /// S5 editor pane shell (#815 / #875). The Info inspector is a
  /// toggleable `.inspector(isPresented:)` on the center column rather
  /// than a persistent `detail:` column — so the editor's `(i)` button
  /// can show/hide it, and toggling never changes the center subtree's
  /// identity (the `EditorSessionHost`'s `@State` armed-tool / fine-mode
  /// survives, #816). Like Preview it has no sources sidebar, so the photo
  /// always has the whole window.
  private var editorFullImage: some View {
    NavigationStack {
      centerColumn
        // The EditorView's own PillHeader shows the filename, so
        // suppress the navigation title to avoid a duplicate
        // (notably the inline title on iPad).
        .navigationTitle("")
        .toolbar { toolbarContent() }
        .inspector(isPresented: $editorDetailVisible) {
          DetailPanel(session: selectedSession)
            // `.inspectorColumnWidth` is the inspector analogue
            // of `navigationSplitViewColumnWidth` — clamps the
            // Info rail to a sensible macOS width.
            .inspectorColumnWidth(min: 240, ideal: 280, max: 360)
        }
    }
  }

  #if os(iOS)
    @Environment(\.dronePanel) private var dronePanel
  #endif

  private var browse: some View {
    VStack(spacing: 0) {
      splitView
      if let browseHeader, !isKeyboardUp {
        BrowsePathLine(
          model: browseHeader, trail: browseVM.folderTrail, onNavigateFolder: onNavigateFolder)
      }
    }
    #if os(iOS)
      .onReceive(
        NotificationCenter.default.publisher(for: UIResponder.keyboardWillShowNotification)
      ) { _ in isKeyboardUp = true }
      .onReceive(
        NotificationCenter.default.publisher(for: UIResponder.keyboardWillHideNotification)
      ) { _ in isKeyboardUp = false }
      // The covered folder must not answer the keyboard.
      .disabled(dronePanel != nil)
      .accessibilityHidden(dronePanel != nil)
      .overlay {
        if let dronePanel, let browseHeader {
          DroneImportScreen(
            model: dronePanel, header: browseHeader, isPhone: false, trail: browseVM.folderTrail
          )
        }
      }
    #endif
  }

  private var splitView: some View {
    NavigationSplitView(
      columnVisibility: $columnVisibility, preferredCompactColumn: $compactColumn
    ) {
      sidebar()
        .navigationSplitViewColumnWidth(min: 180, ideal: 220, max: 280)
        #if os(iOS)
          .toolbar(removing: browseHeader == nil ? nil : .sidebarToggle)
        #endif
    } detail: {
      centerColumn
        .navigationTitle("Library — \(libraryTitle)")
        .toolbar { toolbarContent() }
    }
    .navigationSplitViewStyle(.balanced)
  }

  private var centerColumn: AppShellCenterColumn {
    AppShellCenterColumn(
      isFullImage: isFullImage,
      usePreview: usePreview,
      selectedSession: selectedSession,
      browseDisplayMode: $browseDisplayMode,
      browseVM: browseVM,
      sessions: $sessions,
      sessionBuffer: sessionBuffer,
      onGrantPhotosAccess: onGrantPhotosAccess,
      onNavigateFolder: onNavigateFolder,
      currentRootBookmark: currentRootBookmark,
      onDropAssetsOnFolder: onDropAssetsOnFolder,
      onOpenEditor: onOpenEditor,
      onPrimeSession: onPrimeSession,
      onPrimeVisibleCell: onPrimeVisibleCell,
      onReadGridFilterMetadata: onReadGridFilterMetadata,
      onFullImageFallback: onFullImageFallback,
      onEditorDismiss: onEditorDismiss,
      onEditorInfo: onEditorInfo,
      onEditorSelectAsset: onEditorSelectAsset,
      onPreviewEdit: onPreviewEdit,
      onPreviewDismiss: onPreviewDismiss,
      onLeavePhoto: onLeavePhoto,
      onMergePanorama: onMergePanorama,
      onEditMetadata: onEditMetadata,
      onBatchRename: onBatchRename,
      onExportRecipes: onExportRecipes,
      browseHeader: browseHeader,
      onTrashAssets: onTrashAssets,
      onExport: onExport,
      onMove: onMove,
      clipboard: clipboard
    )
  }
}
