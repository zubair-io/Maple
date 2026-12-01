// SecondAppEditor.swift — a full editor, presented by an app that is not Maple.

import MapleEditorUI
import MapleRender
import SwiftUI

/// The editor screen on one file. The app decides what closing means and
/// which export panel to present; the editor owns everything else.
public struct SecondAppEditor<ExportPanel: View>: View {
  @State private var session: EditSession
  let onClose: () -> Void
  let onInfo: () -> Void
  let exportPanel: (EditSession) -> ExportPanel

  public init(
    fileURL: URL, onClose: @escaping () -> Void, onInfo: @escaping () -> Void = {},
    @ViewBuilder exportPanel: @escaping (EditSession) -> ExportPanel
  ) {
    _session = State(initialValue: EditSession(asset: AssetRef(url: fileURL)))
    self.onClose = onClose
    self.onInfo = onInfo
    self.exportPanel = exportPanel
  }

  public var body: some View {
    EditorSessionHost(session: session, onDismiss: onClose, onInfo: onInfo)
      .environment(\.editorExportPanel) { session in AnyView(exportPanel(session)) }
  }
}

/// The editor view itself, for an app that owns the session and its state:
/// here the app builds `EditorState` and keeps it for the editor's lifetime.
public struct SecondAppEditorScreen: View {
  @State private var state: EditorState
  let onClose: () -> Void

  public init(session: EditSession, onClose: @escaping () -> Void) {
    _state = State(initialValue: EditorState(session: session))
    self.onClose = onClose
  }

  public var body: some View {
    EditorView(state: state, onDismiss: onClose, onInfo: {})
  }
}
