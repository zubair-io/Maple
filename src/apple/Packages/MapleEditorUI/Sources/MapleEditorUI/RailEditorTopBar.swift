// RailEditorTopBar.swift — the Transit 5.4 editor's pill and round Close.

import MapleCanvasUI
import MapleRender
import MapleUI
import SwiftUI

struct RailEditorTopBar: View {
  @Bindable var state: EditorState
  let layout: RailEditorLayout
  let width: CGFloat
  /// While a slider moves only the histogram stays.
  let isDragging: Bool
  let onClose: () -> Void
  let onShare: () -> Void
  let onInfo: () -> Void
  let onWorkflow: () -> Void
  @Binding var showsScope: Bool
  @Binding var showsScopesPanel: Bool

  @Environment(\.editorCommandRouter) private var router
  @Environment(\.photoShowsClose) private var showsClose

  /// The pill's buttons and Close leave no room for the histogram below this.
  private static let narrowest: CGFloat = 446
  private static let iconSize: CGFloat = 18

  private var showsGraph: Bool { width >= Self.narrowest && layout != .short }

  var body: some View {
    ZStack(alignment: .leading) {
      if !showsGraph && (isDragging || EditorHistogramChip.isLoading(state.session)) {
        graph(width: 104)
      }
      if layout == .side {
        ZStack(alignment: .trailing) {
          pill.frame(maxWidth: .infinity)
          if showsClose { close }
        }
      } else {
        HStack(spacing: 6) {
          Spacer(minLength: 0)
          pill
          if showsClose { close }
        }
      }
    }
    .padding(.horizontal, layout == .side ? TransitTokens.space[3] : 10)
    .padding(.top, layout == .side ? TransitTokens.space[1] : 0)
    .foregroundStyle(MuiTokens.textMain)
    .buttonStyle(.plain)
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("editor-pill-header")
  }

  private var pill: some View {
    HStack(spacing: 0) {
      if showsGraph {
        graph(width: layout == .side ? 100 : 72).padding(.leading, 2)
      }
      HStack(spacing: 0) {
        EditorAutoButton(state: state, iconSize: Self.iconSize)
          .id(ObjectIdentifier(state.session))
        Button {
          router?.perform(.undo, assetID: state.session.asset.id)
        } label: {
          Image(systemName: "arrow.uturn.backward")
            .font(.system(size: Self.iconSize))
            .frame(width: 44, height: 44)
            .contentShape(Rectangle())
        }
        .disabled(!state.canUndo)
        .accessibilityLabel("Undo")
        .accessibilityIdentifier("editor-undo")
        .help("Undo (⌘Z)")
        EditorCompareButton(state: state)
        EditorMoreMenu(
          state: state, onShare: onShare, onInfo: onInfo, onWorkflow: onWorkflow,
          showsScope: $showsScope, showsScopesPanel: $showsScopesPanel,
          scopesPanelAvailable: !layout.usesRuler, hasBeforeButton: true, iconSize: Self.iconSize)
      }
      .opacity(isDragging ? 0 : 1)
    }
    .padding(.horizontal, 2)
    .frame(height: 48)
    .background { Capsule().editorPlate().opacity(isDragging ? 0 : 1) }
    .fixedSize()
    .coversCanvas()
  }

  private var close: some View {
    Button(action: onClose) {
      Image(systemName: "xmark")
        .font(.system(size: Self.iconSize))
        .frame(width: 48, height: 48)
        .background { Circle().editorPlate() }
        .contentShape(Circle())
    }
    .opacity(isDragging ? 0 : 1)
    .accessibilityLabel("Close")
    .accessibilityIdentifier("editor-back")
    .help("Close (Esc)")
    .coversCanvas()
  }

  private func graph(width: CGFloat) -> some View {
    EditorHistogramChip(session: state.session).frame(width: width)
  }
}

extension Shape {
  /// The plate Transit draws controls on over a photo.
  func editorPlate() -> some View {
    fill(MuiTokens.surface.opacity(0.92))
      .shadow(color: MuiTokens.overPhotoPlate.opacity(0.5), radius: 5, y: 1)
  }
}
