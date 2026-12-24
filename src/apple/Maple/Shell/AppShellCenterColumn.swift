// AppShellCenterColumn.swift — shared center-column body for the
// Mac/iPad NavigationSplitView and the iPhone NavigationStack.
//
// Lifted out of AppShell.swift / AppShellMacLayout.swift as part of the
// multi-PR split tracked in #123 (slice 5, final). Pre-slice-5 the same
// BrowseGrid / editor switch lived once in
// `AppShellMacLayout.centerColumn` and once in `AppShell.iPhoneMain`,
// drifting independently. Centralising it means only one place renders
// the three center views, and only one set of bindings + callbacks
// needs to be maintained.
//
// State surface: the view is pure-presentation — every callback below
// forwards into an AppShell action method (or, on Mac, into the layout
// struct that wraps this view). The struct does not know about
// security-scope or sidebar callbacks.

import MapleCore
import MapleEditorUI
import MapleLibraryUI
import SwiftUI

struct AppShellCenterColumn: View {
  /// Layout density signal from AppShell. The iPhone shell renders the
  /// responsive S2 `LibraryGrid`; iPad / Mac keep the mature
  /// `BrowseGrid` (folders, error banner, keyboard shortcuts) to avoid
  /// regressing desktop behaviour in this PR.
  @Environment(\.mapleLayout) private var layout

  /// True iff an image is open (either the Fast Preview surface or the S5
  /// editor). The view renders an image surface in that case; otherwise it
  /// renders the explorer grid.
  /// Always `false` on the iPhone shell, which pushes `PreviewDestination` /
  /// `EditorDestination` onto its own `NavigationStack` instead of routing
  /// through this flag.
  let isFullImage: Bool
  /// When true (and `isFullImage`) the image surface is the fast static
  /// `PreviewView` (Fast Preview §1) rather than the S5 editor. Unlike the
  /// editor, Preview keys off `browseVM.selectedAsset` (an `AssetRef`) and
  /// does NOT require a resolved `selectedSession` — it mounts no render
  /// pipeline. Defaults to `false`; only the Mac/iPad pane shell sets it
  /// (the iPhone shell pushes `PreviewDestination` onto its own
  /// NavigationStack instead).
  var usePreview: Bool = false
  let selectedSession: EditSession?
  @Binding var browseDisplayMode: GridDisplayMode
  let browseVM: BrowseViewModel
  @Binding var sessions: [AssetRef.ID: EditSession]

  /// Full image steps through photos in the order the grid shows them, folded
  /// days included. A narrow iPad window's grid doesn't arrange them.
  private var fullImageOrder: [AssetRef] {
    #if os(iOS)
      if layout == .phone { return browseVM.assets }
    #endif
    return browseVM.arrangedOrder(browseVM.assets, sessions: sessions, includingFolded: true)
  }
  let sessionBuffer: BrowseSessionBuffer<AssetRef.ID, EditSession>

  // Center-column callbacks — forward into AppShell action methods.
  let onGrantPhotosAccess: () -> Void
  let onNavigateFolder: (URL) -> Void
  /// iPhone only: live window-space frame of the Library grid's selected
  /// tile, for the Preview hero (`PhoneLibraryView`).
  var onSelectedTileFrameChange: ((CGRect) -> Void)? = nil
  /// iPhone only: the photo whose tile is blanked while the Preview hero
  /// carries it.
  var hiddenTileID: AssetRef.ID? = nil
  /// Security-scope bookmark for the currently-browsed local folder,
  /// forwarded to `BrowseGrid`'s folder tiles as drop targets (#2779).
  /// `nil` outside a local-folder browse (PhotoKit/SMB) — see
  /// `BrowseGrid.currentRootBookmark`'s doc comment.
  var currentRootBookmark: Data? = nil
  /// Drop-onto-folder-tile (#2779), forwarded to `BrowseGrid`. `nil`
  /// disables it (e.g. previews).
  var onDropAssetsOnFolder: ((URL, Data, Set<AssetRef.ID>?, Bool) -> Void)? = nil
  let onOpenEditor: (AssetRef) -> Void
  /// iPhone only: a Library tile tap with the tile's window-space frame,
  /// for the Preview hero to grow out of. Mac / iPad surfaces keep
  /// `onOpenEditor`.
  var onOpenTile: (AssetRef, CGRect) -> Void = { _, _ in }
  let onPrimeSession: (AssetRef) async -> Void
  let onPrimeVisibleCell: (AssetRef) async -> Void
  let onReadGridFilterMetadata: @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata
  /// Recover from a vanished selection by flipping back to Browse.
  let onFullImageFallback: () -> Void
  /// S5 EditorView dismiss (back to browse). Only used when `isFullImage`
  /// is true and `usePreview` is false; defaults to no-op so the iPhone
  /// shell needn't supply it. #815.
  var onEditorDismiss: () -> Void = {}
  /// S5 EditorView Info affordance (reveals the DetailPanel column). Only
  /// used when `isFullImage` is true and `usePreview` is false; defaults to
  /// no-op. #815.
  var onEditorInfo: () -> Void = {}
  /// S5 EditorView filmstrip-rail tap (#3402) — switch the edited asset IN
  /// PLACE, `mode` staying `.editing`. Deliberately distinct from
  /// `onOpenEditor`, which is the grid's open and lands on Preview
  /// (`imageOpenMode`). Only used when `isFullImage` is true and
  /// `usePreview` is false; defaults to no-op so the iPhone shell (which
  /// never reaches that branch) needn't supply it.
  var onEditorSelectAsset: (AssetRef) -> Void = { _ in }
  /// Preview's Edit button — flip the pane shell into the editor
  /// (`mode = .editing`). Only used when `usePreview` is true; defaults to
  /// no-op. Fast Preview §1.
  var onPreviewEdit: (AssetRef) -> Void = { _ in }
  /// Preview's back button — return to the browse grid (`mode = .browse`).
  /// Distinct from `onEditorDismiss` (which returns the EDITOR to Preview,
  /// per the spec's `grid → Preview → Editor` back stack). Only used when
  /// `usePreview` is true. Fast Preview §1.
  var onPreviewDismiss: () -> Void = {}
  /// Called when the user taps "Merge to Panorama…" from the BrowseGrid
  /// multi-select action bar (M2, #1236). nil suppresses the bar.
  var onMergePanorama: (() -> Void)? = nil
  /// Called when the user taps "Edit Metadata…" from the BrowseGrid
  /// multi-select action bar (M4, #1629). nil hides the button.
  var onEditMetadata: (() -> Void)? = nil
  /// Called when the user taps "Batch Rename…" from the BrowseGrid
  /// multi-select action bar (#2641). nil hides the button.
  var onBatchRename: (() -> Void)? = nil
  /// macOS Export recipes from the BrowseGrid multi-select action bar
  /// (#5435). nil hides the button.
  var onExportRecipes: (() -> Void)? = nil
  /// The folder head and path line (#6791); nil keeps the navigation bar.
  var browseHeader: BrowseHeaderModel? = nil
  /// Delete key / "Move to Trash" context-menu item on BrowseGrid (#2653).
  /// nil disables both.
  var onTrashAssets: (([AssetRef.ID]) -> Void)? = nil
  var onExport: (([AssetRef]) -> Void)? = nil
  var onMove: (([AssetRef.ID]) -> Void)? = nil
  /// App-level copy/paste/sync-adjustments clipboard (#944). nil hides the
  /// selection bar's paste/sync buttons and disables the ⌘C/⌘V shortcuts
  /// (e.g. previews).
  var clipboard: AdjustmentClipboard? = nil

  var body: some View {
    // The center column switches between the explorer grid (browse
    // mode) and the full-image surface (Preview or the S5 editor). Per
    // the mockup, these are two different center views — not a
    // side-by-side. Double-click on a thumbnail flips the mode.
    if isFullImage {
      if usePreview {
        // Fast static Preview surface (Fast Preview §1). Keys off the
        // browse VM's selected AssetRef — NOT a resolved session — so
        // it never boots a render. Prev/next + filmstrip drive
        // `browseVM.selectedID` only — `mode` stays `.preview`
        // (#3402); Edit flips the shell to `.editing`.
        if let previewAsset = browseVM.selectedAsset {
          PreviewView(
            asset: previewAsset,
            assets: fullImageOrder,
            source: browseVM.currentSource,
            sessions: $sessions,
            onDismiss: onPreviewDismiss,
            onEdit: onPreviewEdit,
            // Prime the sibling's session as iPhone's Preview does, so
            // Edit (and the Info pane) land on a source-aware session
            // instead of a session-local fallback (#4713).
            onSelectAsset: { asset in
              browseVM.selectedID = asset.id
              Task { await onPrimeSession(asset) }
            }
          )
        } else {
          Color.clear.onAppear { onFullImageFallback() }
        }
      } else if let session = selectedSession {
        // S5 EditorView in the Mac/iPad pane shell (#815). Hosted by
        // `EditorSessionHost` so the `EditorState` lives in `@State`
        // for the editor's lifetime — building it inline would reset
        // armed-tool / fine-mode on every SwiftUI re-render. The
        // filmstrip is wired from the browse VM's current asset list
        // so siblings are tappable, and a sibling tap stays in the
        // editor (`onEditorSelectAsset`, #3402) — NOT `onOpenEditor`,
        // whose Preview landing used to eject the user mid-edit.
        EditorSessionHost(
          session: session,
          filmstripAssets: fullImageOrder,
          filmstripSource: browseVM.currentSource,
          onDismiss: onEditorDismiss,
          onInfo: onEditorInfo,
          onSelectAsset: onEditorSelectAsset,
          onSessionActive: { AgentEditService.shared.activate($0) },
          onSessionInactive: { AgentEditService.shared.deactivate($0) }
        )
        .environment(\.editorExportPanel) { session in AnyView(ExportPanel(session: session)) }
      } else {
        // The session is missing while editing: prime it through the
        // shell's source-aware factory and let `selectedSession` mount
        // the editor on the next pass (#4713). Only a selection with no
        // asset at all drops back to browse.
        Color.clear.task {
          guard let asset = browseVM.selectedAsset else { return onFullImageFallback() }
          await onPrimeSession(asset)
        }
      }
    } else {
      // Responsive-program S2 (#623): on phone, the Library tab
      // renders the new responsive 3-col edge-bleed grid with
      // filter chips. iPad / Mac keep BrowseGrid for now to
      // preserve folder navigation, the error banner, and the
      // existing keyboard-cull shortcuts. The two share the
      // `LibraryCell` thumbnail component so visual chrome stays
      // consistent. A follow-up will unify the tablet / desktop
      // paths onto `LibraryGrid`.
      #if os(iOS)
        if layout == .phone {
          LibraryGrid(
            vm: browseVM,
            sessions: $sessions,
            sessionBuffer: sessionBuffer,
            displayMode: $browseDisplayMode,
            onOpenEditor: onOpenTile,
            onPrimeVisibleCell: onPrimeVisibleCell,
            onReadGridFilterMetadata: onReadGridFilterMetadata,
            onNavigateFolder: onNavigateFolder,
            // #2924: the phone branch used to drop this on the
            // floor, leaving the Photos permission panel with a
            // dead Connect button (and, before the empty state
            // itself landed, no panel at all).
            onGrantPhotosAccess: onGrantPhotosAccess,
            onSelectedFrameChange: onSelectedTileFrameChange,
            hiddenTileID: hiddenTileID,
            onMergePanorama: onMergePanorama,
            onEditMetadata: onEditMetadata,
            onBatchRename: onBatchRename,
            onTrashAssets: onTrashAssets,
            onExport: onExport,
            onMove: onMove,
            clipboard: clipboard
          )
        } else {
          BrowseGrid(
            vm: browseVM,
            sessions: $sessions,
            sessionBuffer: sessionBuffer,
            displayMode: $browseDisplayMode,
            onGrantPhotosAccess: onGrantPhotosAccess,
            onNavigateFolder: onNavigateFolder,
            currentRootBookmark: currentRootBookmark,
            onDropAssetsOnFolder: onDropAssetsOnFolder,
            onOpenEditor: onOpenEditor,
            onPrimeVisibleCell: onPrimeVisibleCell,
            onReadGridFilterMetadata: onReadGridFilterMetadata,
            onMergePanorama: onMergePanorama,
            onEditMetadata: onEditMetadata,
            onBatchRename: onBatchRename,
            onExportRecipes: onExportRecipes,
            header: browseHeader,
            onTrashAssets: onTrashAssets,
            clipboard: clipboard
          )
        }
      #else
        BrowseGrid(
          vm: browseVM,
          sessions: $sessions,
          sessionBuffer: sessionBuffer,
          displayMode: $browseDisplayMode,
          onGrantPhotosAccess: onGrantPhotosAccess,
          onNavigateFolder: onNavigateFolder,
          currentRootBookmark: currentRootBookmark,
          onDropAssetsOnFolder: onDropAssetsOnFolder,
          onOpenEditor: onOpenEditor,
          onPrimeVisibleCell: onPrimeVisibleCell,
          onReadGridFilterMetadata: onReadGridFilterMetadata,
          onMergePanorama: onMergePanorama,
          onEditMetadata: onEditMetadata,
          onBatchRename: onBatchRename,
          onExportRecipes: onExportRecipes,
          header: browseHeader,
          onTrashAssets: onTrashAssets,
          clipboard: clipboard
        )
      #endif
    }
  }
}
