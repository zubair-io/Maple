// RailEditorRuler.swift — a phone's adjustments: the group's sliders by name,
// and one tape ruler for the open one.

import MapleRender
import MapleUI
import SwiftUI

struct RailEditorRuler: View {
  @Bindable var state: EditorState
  let tools: [Tool]
  let onInteraction: (Tool, Bool) -> Void

  private var picked: Tool {
    tools.contains(state.armedTool) ? state.armedTool : tools.first ?? .exposure
  }

  var body: some View {
    let row = LivingSliderRow(state: state, tool: picked, style: .tape) { active in
      onInteraction(picked, active)
    }
    VStack(spacing: 0) {
      names
      Rectangle().fill(MuiTokens.textMain.opacity(0.08)).frame(height: 1)
      if state.armedTool == picked && state.armedSubParams.count > 1 {
        SubParamRow(state: state).padding(.horizontal, 18).padding(.top, TransitTokens.space[1])
      }
      Text(row.readout)
        .font(.system(size: 15, weight: .medium, design: .monospaced))
        .foregroundStyle(row.isChanged ? MuiTokens.changed : MuiTokens.textMain)
        .padding(.top, TransitTokens.space[1])
        .accessibilityHidden(true)
      row.accessibilityIdentifier("editor-drag-bar")
    }
    #if DEBUG
      .modifier(UITestStepCount(value: state.armedDisplayValue))
    #endif
  }

  private var names: some View {
    ScrollViewReader { proxy in
      ScrollView(.horizontal, showsIndicators: false) {
        HStack(spacing: 0) {
          ForEach(tools, id: \.self, content: name)
        }
        .padding(.horizontal, 10)
      }
      .onChange(of: picked, initial: true) { _, tool in
        withAnimation(MuiTokens.Motion.groupSwap) { proxy.scrollTo(tool) }
      }
    }
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("editor-tool-row")
  }

  private func name(_ tool: Tool) -> some View {
    let row = LivingSliderRow(state: state, tool: tool, style: .tape)
    let isPicked = tool == picked
    return Button {
      state.arm(tool: tool)
    } label: {
      VStack(alignment: .leading, spacing: 1) {
        Text(tool.displayName)
          .font(.custom("Lato-Regular", size: 13))
          .foregroundStyle(MuiTokens.textMain.opacity(isPicked ? 1 : TransitTokens.ink2))
        Text(row.readout)
          .font(.system(size: 12, design: .monospaced))
          .foregroundStyle(
            row.isChanged ? MuiTokens.changed : MuiTokens.textMain.opacity(TransitTokens.ink3)
          )
          .opacity(isPicked ? 0 : 1)
      }
      .frame(minHeight: 50)
      .overlay(alignment: .bottom) {
        if isPicked { Rectangle().fill(MuiTokens.active).frame(height: 2) }
      }
      .padding(.horizontal, 10)
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .id(tool)
    .accessibilityLabel(tool.displayName)
    .accessibilityValue(row.readout)
    .accessibilityAddTraits(isPicked ? .isSelected : [])
    .accessibilityIdentifier("editor-tool-\(tool.rawValue)")
    .editorSelectionHaptic(isSelected: isPicked)
  }
}
