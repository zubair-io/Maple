import MapleRender
import MapleCanvasUI
import SwiftUI

/// Native floating photo controls. Secondary commands remain available in More.
public struct PillHeader: View {
  @Bindable var state: EditorState
  @Environment(\.editorCommandRouter) private var router
  let onBack: () -> Void
  let onShare: () -> Void
  let onInfo: () -> Void
  let onWorkflow: () -> Void
  @Binding var showsScope: Bool
  @Binding var showsScopesPanel: Bool
  let scopesPanelAvailable: Bool
  /// The open Duo carries the group switcher in this row (#5710).
  var showsGroupSwitcher = false

  public init(
    state: EditorState,
    onBack: @escaping () -> Void,
    onShare: @escaping () -> Void,
    onInfo: @escaping () -> Void,
    onWorkflow: @escaping () -> Void,
    showsScope: Binding<Bool>,
    showsScopesPanel: Binding<Bool>,
    scopesPanelAvailable: Bool,
    showsGroupSwitcher: Bool = false
  ) {
    self.state = state
    self.onBack = onBack
    self.onShare = onShare
    self.onInfo = onInfo
    self.onWorkflow = onWorkflow
    self._showsScope = showsScope
    self._showsScopesPanel = showsScopesPanel
    self.scopesPanelAvailable = scopesPanelAvailable
    self.showsGroupSwitcher = showsGroupSwitcher
  }

  public var body: some View {
    header
      .buttonStyle(.plain)
      .accessibilityElement(children: .contain)
      .accessibilityIdentifier("editor-pill-header")
  }

  @ViewBuilder private var header: some View {
    #if os(iOS)
      if showsGroupSwitcher {
        FloatingImageHeader(identifierPrefix: "editor", onBack: onBack) {
          EditorHistogramChip(session: state.session)
        } trailing: {
          actions
        } accessory: {
          EditorGroupSwitcher(state: state)
            .accessibilityIdentifier("editor-header-groups")
        }
      } else {
        plainHeader
      }
    #else
      plainHeader
    #endif
  }

  private var plainHeader: some View {
    FloatingImageHeader(identifierPrefix: "editor", onBack: onBack) {
      EditorHistogramChip(session: state.session)
    } trailing: {
      actions
    }
  }

  @ViewBuilder private var actions: some View {
    EditorAutoButton(state: state)
      .id(ObjectIdentifier(state.session))

    Button {
      perform(.undo)
    } label: {
      Image(systemName: "arrow.uturn.backward")
        .font(.system(size: 22))
        .frame(width: 44, height: 44)
        .contentShape(Rectangle())
    }
    .disabled(!state.canUndo)
    .accessibilityLabel("Undo")
    .accessibilityIdentifier("editor-undo")
    .help("Undo (⌘Z)")

    EditorMoreMenu(
      state: state, onShare: onShare, onInfo: onInfo, onWorkflow: onWorkflow,
      showsScope: $showsScope, showsScopesPanel: $showsScopesPanel,
      scopesPanelAvailable: scopesPanelAvailable)
  }

  private func perform(_ command: EditorCommandRouter.Command) {
    router?.perform(command, assetID: state.session.asset.id)
  }
}
