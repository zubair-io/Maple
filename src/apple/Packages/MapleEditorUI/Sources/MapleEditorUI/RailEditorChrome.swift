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
  @Environment(\.editorShadesFoot) private var shadesFoot
  @Environment(\.statusRegions) private var statusRegions

  var body: some View {
    GeometryReader { geometry in
      let layout = RailEditorLayout(size: geometry.size)
      ZStack {
        if shadesFoot { footShade(over: geometry.safeAreaInsets.bottom) }
        // A hidden panel shows no value, so the photo does.
        if isFolded { EditorValueHUD(state: state) }
        scopes(layout)
        controls(layout, in: geometry)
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
    .preference(key: PhotoChromeOpacityKey.self, value: dragged == nil ? 1 : 0)
    .animation(.easeOut(duration: 0.16), value: dragged)
    .onChange(of: state.armedTool) { isFolded = false }
  }

  /// Starts one line's height above the host's own line, under every control.
  private func footShade(over foot: CGFloat) -> some View {
    LinearGradient(
      colors: [MuiTokens.bg.opacity(0), MuiTokens.bg.opacity(0.86)],
      startPoint: .top, endPoint: .bottom
    )
    .frame(height: foot + 56)
    .frame(maxHeight: .infinity, alignment: .bottom)
    .ignoresSafeArea(edges: [.horizontal, .bottom])
    .opacity(dragged == nil ? 1 : 0)
    .allowsHitTesting(false)
  }

  @ViewBuilder private func controls(_ layout: RailEditorLayout, in geometry: GeometryProxy)
    -> some View
  {
    let size = geometry.size
    switch layout {
    case .side:
      let columnTop = RailEditorLayout.statusColumnTop(
        size: size, trailingInset: geometry.safeAreaInsets.trailing,
        occlusions: geometry.statusRegions(window: statusRegions))
      let top = columnTop ?? RailEditorLayout.sideTop(height: size.height)
      HStack(alignment: .top, spacing: TransitTokens.space[1] + 4) {
        panel(layout, in: size, sideTop: top)
        tools(layout)
          .frame(width: RailEditorLayout.railWidth)
          .background { railPlate }
      }
      .modifier(RailEditorFootprint())
      .padding(.top, top)
      .padding(.trailing, 14)
      .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
      .ignoresSafeArea(.container, edges: columnTop == nil ? [] : .trailing)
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

  @ViewBuilder private func panel(
    _ layout: RailEditorLayout, in size: CGSize, sideTop: CGFloat = 0
  ) -> some View {
    if !isFolded {
      RailEditorPanel(
        state: state, presets: presets, layout: layout,
        maxHeight: layout.panelMaxHeight(in: size, sideTop: sideTop), dragged: $dragged,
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

/// The controls own the wheel over them, and bound where a photo can be
/// panned clear of them.
private struct RailEditorFootprint: ViewModifier {
  func body(content: Content) -> some View {
    content
      .reportsWheelExclusion(in: "editorCanvas", active: true)
      .coversCanvas()
  }
}
