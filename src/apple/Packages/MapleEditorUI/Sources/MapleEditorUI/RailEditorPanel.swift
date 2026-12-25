// RailEditorPanel.swift — the Transit 5.4 adjustments panel. One group's
// sliders, or the open tool's own controls, under one title.

import MapleRender
import MapleUI
import SwiftUI

struct RailEditorPanel: View {
  @Bindable var state: EditorState
  let presets: PresetStore
  let layout: RailEditorLayout
  let maxHeight: CGFloat
  @Binding var dragged: Tool?
  let onFold: () -> Void

  /// The group whose choices, not its sliders, fill a phone's panel.
  @State private var setupGroup: ToolGroup?
  @State private var contentHeight: CGFloat = 0
  @Environment(\.mapleLayout) private var density

  /// Tools without a slider of their own. Those of `subtools` open inside
  /// their group; the others take the whole panel.
  private static let bodies: Set<Tool> = [
    .crop, .toneCurve, .mask, .heal, .presets, .hsl, .bwMix, .colorGrade, .filmLook,
    .lensCorrections, .defringe, .geometry,
  ]
  private static let subtools: [ToolGroup: [Tool]] = [
    .color: [.hsl, .bwMix],
    .effects: [.colorGrade, .filmLook],
    .detail: [.lensCorrections, .defringe, .geometry],
  ]
  private static let setupLabels: [ToolGroup: String] = [.color: "Profile", .detail: "Demosaic"]

  private var group: ToolGroup { state.armedGroup }
  private var showsSliders: Bool { !Self.bodies.contains(state.armedTool) }
  private var subtools: [Tool] {
    state.visible(among: Self.subtools[group] ?? [])
  }
  private var isInGroup: Bool { showsSliders || subtools.contains(state.armedTool) }
  private var showsSetup: Bool { layout.usesRuler && showsSliders && setupGroup == group }
  private var title: String { isInGroup ? group.displayName : state.armedTool.displayName }

  /// The tools with a slider in `group`, in the order the panel lists them.
  static func sliders(in group: ToolGroup) -> [Tool] {
    Tool.tools(in: group).filter {
      $0.isWired && !bodies.contains($0) && ToolValueMapping.displayRange(for: $0) != nil
    }
  }

  var body: some View {
    VStack(spacing: 0) {
      if !layout.usesRuler || !isInGroup { header.opacity(dragged == nil ? 1 : 0) }
      if isInGroup && !subtools.isEmpty { subtoolRow.opacity(dragged == nil ? 1 : 0) }
      ScrollViewReader { proxy in
        ScrollView(.vertical) {
          content
            .environment(\.editorSliderStyle, .line)
            .environment(\.mapleLayout, layout.usesRuler ? .phone : density)
            .fixedSize(horizontal: false, vertical: true)
            .onGeometryChange(for: CGFloat.self) {
              $0.size.height
            } action: {
              contentHeight = $0
            }
        }
        .scrollBounceBehavior(.basedOnSize)
        .frame(height: min(contentMaxHeight, contentHeight))
        .onChange(of: state.armedTool) { _, tool in
          guard dragged == nil else { return }
          withAnimation(MuiTokens.Motion.groupSwap) { proxy.scrollTo(tool) }
        }
      }
    }
    .padding(.bottom, layout.usesRuler ? 0 : 10)
    .background {
      if !layout.usesRuler {
        RoundedRectangle(cornerRadius: 5).editorPlate().opacity(dragged == nil ? 1 : 0)
      }
    }
    .accessibilityElement(children: .contain)
    .accessibilityLabel(title)
    .accessibilityIdentifier("editor-adjustments-panel")
  }

  private var contentMaxHeight: CGFloat {
    let header: CGFloat = !layout.usesRuler || !isInGroup ? 44 : 0
    let row: CGFloat = isInGroup && !subtools.isEmpty ? 44 : 0
    return max(maxHeight - header - row - 10, 44)
  }

  private var header: some View {
    HStack(spacing: 0) {
      Text(title)
        .font(.custom("Lato-Regular", size: 18))
        .foregroundStyle(MuiTokens.textMain)
        .accessibilityAddTraits(.isHeader)
        .accessibilityIdentifier("editor-panel-section-\(group.rawValue)")
      Spacer(minLength: 0)
      if isInGroup && groupIsChanged {
        headerButton("rotate_left", label: "Reset \(title)", id: "editor-panel-reset-group") {
          state.resetGroup(group, includingSubParams: true)
        }
      }
      headerButton(
        "expand_more", label: "Hide adjustments", id: "editor-panel-hide", action: onFold)
    }
    .padding(.leading, 18)
    .padding(.trailing, TransitTokens.space[1])
  }

  private var groupIsChanged: Bool {
    Tool.tools(in: group).contains { $0.isWired && state.session.hasEdits($0) }
  }

  private func headerButton(
    _ icon: String, label: String, id: String, action: @escaping () -> Void
  ) -> some View {
    Button(action: action) {
      MuiIcon(name: icon, size: .sm)
        .foregroundStyle(MuiTokens.textMain)
        .frame(width: 44, height: 44)
        .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel(label)
    .accessibilityIdentifier(id)
    .help(label)
  }

  private var subtoolRow: some View {
    ScrollView(.horizontal, showsIndicators: false) {
      HStack(spacing: 18) {
        subtoolButton(
          "Basic", isOpen: showsSliders && !showsSetup, id: "basic", action: openSliders)
        ForEach(subtools, id: \.self) { tool in
          subtoolButton(tool.displayName, isOpen: state.armedTool == tool, id: tool.rawValue) {
            state.arm(tool: tool)
          }
        }
        if layout.usesRuler, let label = Self.setupLabels[group] {
          subtoolButton(label, isOpen: showsSetup, id: "setup") {
            openSliders()
            setupGroup = group
          }
        }
      }
      .padding(.horizontal, 18)
    }
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("editor-subtool-row")
  }

  private func subtoolButton(
    _ label: String, isOpen: Bool, id: String, action: @escaping () -> Void
  ) -> some View {
    Button(action: action) {
      Text(label)
        .font(.custom("Lato-Regular", size: 14))
        .foregroundStyle(MuiTokens.textMain.opacity(isOpen ? 1 : TransitTokens.ink3))
        .frame(height: 44)
        .overlay(alignment: .bottom) {
          if isOpen {
            Rectangle().fill(MuiTokens.active).frame(height: 2).padding(.bottom, 6)
          }
        }
        .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityAddTraits(isOpen ? .isSelected : [])
    .accessibilityIdentifier("editor-subtool-\(id)")
  }

  private func openSliders() {
    setupGroup = nil
    if !showsSliders { state.arm(tool: Self.sliders(in: group).first ?? .exposure) }
  }

  @ViewBuilder private var content: some View {
    switch state.armedTool {
    case .crop:
      EditorCropControls(state: state)
    case .presets:
      EditorPresets(state: state, store: presets) { state.arm(tool: .exposure) }
        .frame(height: min(360, contentMaxHeight))
    case .toneCurve, .mask, .heal, .hsl, .colorGrade, .filmLook, .lensCorrections, .defringe,
      .geometry:
      EditorToolPanel(state: state).padding(.bottom, TransitTokens.space[1])
    case .bwMix:
      VStack(spacing: TransitTokens.space[1]) {
        EditorBlackWhiteToggle(state: state).toggleStyle(.switch).frame(minHeight: 44)
        BlackWhiteMixSection(state: state).disabled(state.session.model.blackWhite != .on)
      }
      .padding(.horizontal, 18)
    default:
      if showsSetup {
        setup
      } else if layout.usesRuler {
        RailEditorRuler(state: state, tools: Self.sliders(in: group), onInteraction: track)
      } else {
        VStack(alignment: .leading, spacing: 0) {
          sliders
          setup.opacity(dragged == nil ? 1 : 0)
        }
      }
    }
  }

  @ViewBuilder private var setup: some View {
    if group == .color {
      ColorAccessoryRow(state: state).padding(.horizontal, 18).padding(.vertical, 8)
    } else if group == .detail {
      DemosaicAccessoryRow(state: state).padding(.horizontal, 18).padding(.vertical, 8)
    }
  }

  private var sliders: some View {
    LazyVGrid(
      columns: Array(
        repeating: GridItem(.flexible(), spacing: 26, alignment: .top),
        count: layout == .stacked ? 2 : 1),
      spacing: 0
    ) {
      ForEach(Self.sliders(in: group), id: \.self) { tool in
        slider(tool)
      }
    }
    .padding(.horizontal, 18)
  }

  private func slider(_ tool: Tool) -> some View {
    VStack(spacing: TransitTokens.space[0]) {
      LivingSliderRow(state: state, tool: tool, style: .line) { track(tool, $0) }
      if state.armedTool == tool && state.armedSubParams.count > 1 {
        SubParamRow(state: state)
      }
    }
    .padding(.vertical, 5)
    .background {
      if dragged == tool {
        Rectangle().fill(MuiTokens.bg.opacity(0.86)).padding(.horizontal, -11)
      }
    }
    .opacity(dragged == nil || dragged == tool ? 1 : 0)
    .id(tool)
  }

  private func track(_ tool: Tool, _ isActive: Bool) {
    dragged = isActive ? tool : nil
  }
}
