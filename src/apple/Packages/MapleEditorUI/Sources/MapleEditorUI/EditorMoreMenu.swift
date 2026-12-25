import MapleCanvasUI
import MapleRender
import SwiftUI

/// The photo actions that have no button of their own in the editor's header.
struct EditorMoreMenu: View {
  @Bindable var state: EditorState
  @Environment(\.editorCommandRouter) private var router
  let onShare: () -> Void
  let onInfo: () -> Void
  let onWorkflow: () -> Void
  @Binding var showsScope: Bool
  @Binding var showsScopesPanel: Bool
  let scopesPanelAvailable: Bool
  /// The header shows Before itself, and has no Reset All beside its tools.
  var hasBeforeButton = false
  var iconSize: CGFloat = 22

  var body: some View {
    Menu {
      Section {
        if !hasBeforeButton {
          Button {
            perform(.compareToggle)
          } label: {
            Label(
              state.session.showingOriginal ? "Show Edited" : "Compare with Original",
              systemImage: "circle.lefthalf.filled"
            )
          }
          .disabled(!state.isDirty && !state.session.showingOriginal)
          .accessibilityIdentifier("editor-before-after")
          .accessibilityValue(state.session.showingOriginal ? "Original" : "Edited")
        }

        Button {
          perform(.redo)
        } label: {
          Label("Redo", systemImage: "arrow.uturn.forward")
        }
        .disabled(!state.canRedo)
        .accessibilityIdentifier("editor-redo")

        if hasBeforeButton {
          Button(action: state.resetToFactoryDefaults) {
            Label("Reset All", systemImage: "arrow.counterclockwise")
          }
          .disabled(!state.isDirty)
          .accessibilityIdentifier("editor-reset-all")
        }
      }

      Section {
        Button("Snapshots and history", action: onWorkflow)
          .disabled(
            state.session.workflow.isBusy || state.autoInProgress
              || state.whiteBalancePicker.isSampling
          )
          .accessibilityLabel("Snapshots and history")
          .accessibilityIdentifier("editor-workflow")

        Button(action: onInfo) {
          Label("Photo Info", systemImage: "info.circle")
        }
        .accessibilityIdentifier("editor-info")

        Button(action: onShare) {
          Label("Share / Export…", systemImage: "square.and.arrow.up")
        }
        .accessibilityIdentifier("editor-share")

        Toggle(isOn: $showsScope) {
          Label("Show Vectorscope", systemImage: "circle.hexagongrid")
        }
        .accessibilityIdentifier("editor-pill-scope")

        if scopesPanelAvailable {
          Toggle(isOn: $showsScopesPanel) {
            Label("Show Scopes", systemImage: "waveform.path.ecg.rectangle")
          }
          .accessibilityIdentifier("editor-pill-scopes")
        }
      }

      Section {
        Button {
          perform(.fit)
        } label: {
          Label("Zoom to Fit", systemImage: "arrow.up.left.and.arrow.down.right")
        }
        .disabled(state.zoom.displayFrameInPoints == nil || state.zoom.isZoomLocked)
        .accessibilityValue(
          state.zoom.provisionalImageSize == nil
            ? FullImageViewVM.zoomAccessibilityLabel(for: state.zoom.effectivePixelScale)
            : CanvasZoomBadge.unknownZoomAccessibilityValue
        )
        .accessibilityIdentifier("editor-pill-zoom")

        Button {
          state.zoom.zoomToFill()
        } label: {
          Label("Zoom to Fill", systemImage: "aspectratio")
        }
        .disabled(state.zoom.displayFrameInPoints == nil || state.zoom.isZoomLocked)
        .accessibilityIdentifier("editor-pill-zoom-fill")
      }
    } label: {
      Image(systemName: "ellipsis")
        .font(.system(size: iconSize))
        .frame(width: 44, height: 44)
        .contentShape(Rectangle())
    }
    #if os(macOS)
      .menuStyle(.button)
      .buttonStyle(.plain)
      .menuIndicator(.hidden)
    #endif
    .accessibilityLabel("More photo actions")
    .accessibilityIdentifier("editor-more")
  }

  private func perform(_ command: EditorCommandRouter.Command) {
    router?.perform(command, assetID: state.session.asset.id)
  }
}
