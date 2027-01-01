import MapleEditorUI
import MapleLibraryUI

// EditorDestination.swift — responsive-program S5 (#625).
//
// Push destination for the iPhone Library tab. Resolves (or creates)
// the per-asset `EditSession`, hands it to an `EditorState`, and renders
// the editor. On dismiss, flushes any pending XMP write so an
// undo-then-leave sequence persists the right value (spec §8 risk #4b).
//
// Lives in the app target so it can touch `EditSession` + `XMPSidecarStore`
// without expanding MapleCore's SwiftUI surface.

#if os(iOS)

  import SwiftUI
  import MapleCore

  struct EditorDestination: View {
    let asset: AssetRef
    let filmstripAssets: [AssetRef]
    let filmstripSource: (any ImageSource)?
    let onSelectAsset: (AssetRef) -> Void
    /// The shell's source-aware session factory (`AppShell.browseSession`).
    /// The fallback below used to build a bare `EditSession(asset:)` with
    /// no remote store, so a PhotoKit / SMB photo that reached the
    /// editor unprimed lost every edit (#4712). Synchronous on purpose:
    /// the editor mounts immediately and the session hydrates its sidecar
    /// lazily on first render, exactly as the primed path does.
    let makeEditSession: (AssetRef) -> EditSession
    /// Back to the Preview beneath, which keeps the canvas and header in
    /// place, so the host closes without a stack slide.
    let onClose: () -> Void
    /// The folders down to the photo's own, for the path line; empty where
    /// the source has none, and then `folderTitle` names it.
    let folders: [URL]
    let folderTitle: String
    /// Leaves for the grid of the folder pressed, nil for the photo's own.
    let onLeave: (URL?) -> Void
    @Binding var sessions: [AssetRef.ID: EditSession]
    let sessionBuffer: BrowseSessionBuffer<AssetRef.ID, EditSession>

    @State private var state: EditorState?
    @State var closing = EditorClose()

    /// Whether the Info inspector sheet is presented. On iPhone the S5
    /// editor is a full-screen NavigationStack push with no room for a
    /// persistent inspector column, so Info is a modal sheet. The header's
    /// `(i)` button toggles it (#875 item 2). `@State` persists across the
    /// editor's lifetime, so the show/hide choice survives re-renders.
    @State private var showInfo = false

    // The Info sheet renders `DetailPanel` → `InfoPanelView` across a
    // `.sheet` boundary, which does NOT inherit custom `EnvironmentKey`
    // values from the presenter. #2518 — the info pane's clickable path row
    // needs the reveal action re-injected across the sheet.
    @Environment(\.revealFolderAction) private var revealFolder
    // #2638 — the Info sheet's filename row needs the same re-injection.
    @Environment(\.assetRename) private var assetRename

    var body: some View {
      Group {
        if let state {
          EditorView(
            state: state,
            onDismiss: { closeToPreview() },
            onInfo: { showInfo.toggle() },
            filmstripAssets: filmstripAssets,
            onSelectAsset: onSelectAsset,
            filmstripSource: filmstripSource
          )
          .photoPathLine(
            PhotoPath(
              folders: folders, folderTitle: folderTitle, photo: asset.displayName,
              onFolder: onLeave, onPreview: { closeToPreview() }),
            isBusy: state.session.workflow.isBusy
          )
          .environment(\.editorArrangement, .rail)
          .environment(\.editorIsClosing, closing.isUnderWay)
          .environment(\.editorExportPanel) { session in AnyView(ExportPanel(session: session)) }
          .sheet(isPresented: $showInfo) {
            NavigationStack {
              DetailPanel(session: state.session)
                .navigationTitle("Info")
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                  ToolbarItem(placement: .topBarTrailing) {
                    Button("Done") { showInfo = false }
                  }
                }
            }
            .environment(\.revealFolderAction, revealFolder)
            .environment(\.assetRename, assetRename)
            .presentationDetents([.medium, .large])
          }
        } else {
          Color.clear
        }
      }
      .stackBackSwipe(onBack: { closeToPreview() })
      // Built on appear too, so an open from Preview has its first frame
      // (#5764) rather than an empty one before the task runs.
      .onAppear(perform: buildState)
      .task(id: asset.id) { buildState() }
      .onDisappear {
        closing.drop()
        // Per S5 spec risk #4b — flush pending XMP write before tear-down
        // so an undo-then-leave persists the right value, not the stale
        // pre-undo value sitting in the debounce window.
        if let session = state?.session {
          // #2009 — persist the developed `<filename>.avif` on exit
          // (GPU readback + any pending idle-debounce frame). Strong
          // `session` capture so the write lands even if the popped
          // destination's session is released right after.
          Task { await session.persistDisplayPreviewOnExit() }
        }
      }
    }

    /// Build (or reuse) the EditSession + EditorState, once per session: a
    /// second build would take Preview's handoff from the first (#5764).
    /// `EditSession.init` is synchronous; the sidecar and as-shot WB load
    /// lazily on first render. Keep ONLY the active asset's session
    /// resident: each holds roughly one large RAW's worth of GPU buffers and
    /// caches, and keeping two 100 MP images jetsam-killed iOS at the ~6 GB
    /// limit (#1660). Dropping the others frees that before the new decode.
    private func buildState() {
      let resident = sessionBuffer.adopt(asset.id, into: &sessions)
      if let state, state.session.asset.id == asset.id,
        resident.map({ $0 === state.session }) ?? true
      {
        return
      }
      guard let resident else {
        sessionBuffer.removeAll(keeping: [])
        sessions = [:]
        state = EditorState(session: makeEditSession(asset))
        return
      }
      sessionBuffer.removeAll(keeping: [asset.id])
      if sessions.count > 1 { sessions = [asset.id: resident] }
      state = EditorState(session: resident)
    }

    /// The editor is only reached from Preview, which picks up the canvas
    /// where the editor left it (#5764).
    private func closeToPreview() {
      closing.start(after: { await state?.handOffDevelopedCanvas() }, then: onClose)
    }
  }

#endif
