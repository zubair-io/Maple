// RailEditorChrome.swift — everything the Transit 5.4 editor draws over the
// photo. The photo keeps the place Preview gave it; these controls float.

import MapleCanvasUI
import MapleRender
import MapleUI
import SwiftUI

struct RailEditorChrome: View {
  @Bindable var state: EditorState
  let presets: PresetStore
  let onClose: () -> Void
  let onShare: () -> Void
  let onInfo: () -> Void
  let onWorkflow: () -> Void
  @Binding var showsScope: Bool
  @Binding var showsScopesPanel: Bool

  @State private var isFolded = false
  @State private var dragged: Tool?

  var body: some View {
    GeometryReader { geometry in
      let layout = RailEditorLayout(size: geometry.size)
      ZStack {
        #if os(iOS)
          if geometry.safeAreaInsets.top > 0 { StatusBarFade() }
        #endif
        // A hidden panel shows no value, so the photo does.
        if isFolded { EditorValueHUD(state: state) }
        scopes(layout)
        controls(layout, in: geometry.size)
          .disabled(!state.session.hasLoadedSidecar)
        VStack(spacing: TransitTokens.space[1]) {
          RailEditorTopBar(
            state: state, layout: layout, width: geometry.size.width, isDragging: dragged != nil,
            onClose: onClose, onShare: onShare, onInfo: onInfo, onWorkflow: onWorkflow,
            showsScope: $showsScope, showsScopesPanel: $showsScopesPanel)
          EditorSidecarLoadNotice(session: state.session)
          Spacer(minLength: 0)
        }
        .statusRowHeaderPlacement(surface: "editor")
        .ignoresSafeArea(edges: .bottom)
      }
    }
    .tint(MuiTokens.primary)
    .animation(.easeOut(duration: 0.16), value: dragged)
    .onChange(of: state.armedTool) { isFolded = false }
  }

  @ViewBuilder private func controls(_ layout: RailEditorLayout, in size: CGSize) -> some View {
    switch layout {
    case .side:
      HStack(alignment: .top, spacing: TransitTokens.space[1] + 4) {
        panel(layout, in: size)
        tools(layout)
          .frame(width: RailEditorLayout.railWidth)
          .background { railPlate }
      }
      .modifier(RailEditorFootprint())
      .padding(.top, RailEditorLayout.sideTop(height: size.height))
      .padding(.trailing, 14)
      .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
    case .stacked:
      VStack(spacing: TransitTokens.space[1] + 4) {
        panel(layout, in: size)
        tools(layout)
          .frame(width: layout.panelWidth(in: size))
          .background { railPlate }
      }
      .modifier(RailEditorFootprint())
      .padding(.bottom, TransitTokens.space[1] + 4)
      .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
    case .ruler:
      VStack(spacing: 0) {
        panel(layout, in: size)
        tools(layout).padding(.horizontal, 2)
      }
      .background(MuiTokens.bg, ignoresSafeAreaEdges: [.bottom, .horizontal])
      .modifier(RailEditorFootprint())
      .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
    case .short:
      VStack(spacing: 0) {
        Spacer(minLength: 0)
        panel(layout, in: size)
        tools(layout)
      }
      .frame(width: RailEditorLayout.shortColumnWidth)
      .background(MuiTokens.bg, ignoresSafeAreaEdges: .all)
      .modifier(RailEditorFootprint())
      .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .trailing)
    }
  }

  @ViewBuilder private func panel(_ layout: RailEditorLayout, in size: CGSize) -> some View {
    if !isFolded {
      RailEditorPanel(
        state: state, presets: presets, layout: layout,
        maxHeight: layout.panelMaxHeight(in: size), dragged: $dragged,
        onFold: { isFolded = true }
      )
      .frame(width: layout.panelWidth(in: size))
      .id(ObjectIdentifier(state.session))
    }
  }

  private func tools(_ layout: RailEditorLayout) -> some View {
    RailEditorTools(state: state, isRow: layout.railIsRow, onPick: pick, onPickExtra: open)
      .opacity(dragged == nil ? 1 : 0)
  }

  private var railPlate: some View {
    RoundedRectangle(cornerRadius: 5).editorPlate().opacity(dragged == nil ? 1 : 0)
  }

  private func scopes(_ layout: RailEditorLayout) -> some View {
    VStack(alignment: .leading, spacing: TransitTokens.space[1]) {
      if showsScope { VectorscopeHud(state: state) }
      if showsScopesPanel && !layout.usesRuler { EditorScopesPanel(state: state) }
    }
    .padding(.leading, TransitTokens.space[3])
    .padding(.top, RailEditorLayout.headerClearance)
    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
  }

  /// Opens a rail entry. Pressing the open group again hides the panel.
  private func pick(_ entry: RailEditorTool) {
    let isOpen = RailEditorTool.open(for: state.armedTool) == entry
    guard let group = entry.group else { return open(.crop) }
    if isOpen {
      isFolded.toggle()
    } else {
      open(RailEditorPanel.sliders(in: group).first ?? .exposure)
    }
  }

  private func open(_ tool: Tool) {
    withAnimation(MuiTokens.Motion.groupSwap) {
      isFolded = false
      state.arm(tool: tool)
    }
  }
}

#if os(iOS)
  /// Keeps the clock and battery readable over a bright photo, with the fade
  /// Preview's bar has at the bottom.
  private struct StatusBarFade: View {
    var body: some View {
      Color.clear
        .frame(height: TransitTokens.space[1])
        .background {
          LinearGradient(
            stops: [
              .init(color: MuiTokens.bg.opacity(0.86), location: 0),
              .init(color: MuiTokens.bg.opacity(0.55), location: 0.55),
              .init(color: MuiTokens.bg.opacity(0), location: 1),
            ],
            startPoint: .top, endPoint: .bottom
          )
          .ignoresSafeArea(edges: [.top, .horizontal])
        }
        .frame(maxHeight: .infinity, alignment: .top)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
  }
#endif

/// The controls own the wheel over them, and bound where a photo can be
/// panned clear of them.
private struct RailEditorFootprint: ViewModifier {
  func body(content: Content) -> some View {
    content
      .reportsWheelExclusion(in: "editorCanvas", active: true)
      .coversCanvas()
  }
}
