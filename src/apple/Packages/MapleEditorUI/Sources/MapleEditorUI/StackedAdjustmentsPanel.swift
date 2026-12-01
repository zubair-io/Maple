// StackedAdjustmentsPanel.swift — shared Apple adjustments inspector (#3252).
// One group at a time, or one dedicated tool panel when Crop, Tone Curve,
// Film, Geometry, Mask, or Heal is armed. The dock buttons and ↑/↓ group
// keys switch the surface. The host repositions this same inspector beside
// the vertical dock or above the compact horizontal dock.

import MapleRender
import MapleEditorUI
import MapleTheme
import MapleUI
import SwiftUI

public struct StackedAdjustmentsPanel: View {
  private static let rowInset: CGFloat = 14
  @Bindable var state: EditorState
  let showsHeader: Bool
  var showsScope = false

  public init(state: EditorState, showsHeader: Bool, showsScope: Bool = false) {
    self.state = state
    self.showsHeader = showsHeader
    self.showsScope = showsScope
  }
  @Environment(\.accessibilityReduceMotion) private var reduceMotion

  public var body: some View {
    VStack(spacing: 0) {
      if showsHeader {
        panelHeader
        Divider()
      }
      ScrollView(.vertical) {
        VStack(spacing: 0) {
          if showsScope {
            VectorscopeHud(state: state).padding(12)
          }
          if state.armedTool == .crop {
            CropToolbar(state: state)
              .id(Tool.crop.rawValue)
          } else {
            groupSection(state.armedGroup)
              .id("group-\(state.armedGroup.rawValue)")
          }
        }
      }
    }
    .background(ProTokens.bg.opacity(ProGlass.opacity), in: RoundedRectangle(cornerRadius: 14))
    .accessibilityElement(children: .contain)
    .accessibilityLabel("Adjustments")
    .accessibilityIdentifier("editor-adjustments-panel")
  }

  private var panelHeader: some View {
    HStack {
      Text("ADJUSTMENTS")
        .font(.caption.weight(.semibold))
        .foregroundStyle(ProTokens.textMuted)
      Spacer(minLength: 0)
      Button {
        state.resetToFactoryDefaults()
      } label: {
        Label {
          Text("Reset All")
        } icon: {
          MuiIcon(name: "rotate_left", size: .sm)
        }
        .font(.caption)
        .foregroundStyle(ProTokens.textMuted)
        .frame(minHeight: 44)
      }
      .buttonStyle(.plain)
      .accessibilityLabel("Reset all adjustments")
      .accessibilityIdentifier("editor-panel-reset-all")
    }
    .padding(.horizontal, Self.rowInset)
  }

  /// Section header: the group's name and its edited-tool count. A plain
  /// label, not a disclosure — the group is chosen in the dock, and the
  /// panel holds nothing else to collapse it against.
  private func groupSection(_ group: ToolGroup) -> some View {
    VStack(spacing: 0) {
      HStack(spacing: 6) {
        Text(sectionTitle(for: group).uppercased())
        Spacer(minLength: 0)
        let count = modifiedCount(in: group)
        if count > 0 { Text("\(count) edited").foregroundStyle(ProTokens.accent) }
      }
      .font(.caption.weight(.semibold))
      .foregroundStyle(ProTokens.textMuted)
      .padding(.horizontal, Self.rowInset)
      .frame(minHeight: 44)
      .accessibilityElement(children: .combine)
      .accessibilityLabel("\(sectionTitle(for: group)) section")
      .accessibilityIdentifier("editor-panel-section-\(group.rawValue)")

      groupSectionBody(group)
    }
  }

  private func groupSectionBody(_ group: ToolGroup) -> some View {
    let sliderTools = state.visibleTools(in: group)
      .filter {
        $0.isWired && $0 != .bwMix && $0 != .colorGrade
          && ToolValueMapping.displayRange(for: $0) != nil
      }
    return VStack(spacing: 12) {
      if group == .light && state.armedTool == .toneCurve {
        ToneCurveSection(state: state).id(Tool.toneCurve.rawValue)
      } else if group == .effects && state.armedTool == .filmLook {
        FilmSection(state: state).id(Tool.filmLook.rawValue)
      } else if group == .detail && state.armedTool == .geometry {
        GeometrySection(state: state).id(Tool.geometry.rawValue)
      } else if group == .detail && state.armedTool == .mask {
        MaskPanel(state: state).id(Tool.mask.rawValue)
      } else if group == .detail && state.armedTool == .heal {
        // Heal (#3409) replaces the Detail stack the same way Mask does:
        // none of Detail's other sliders apply to a repair spot, so showing
        // them alongside the brush would be noise, not signal.
        RetouchPanel(state: state).id(Tool.heal.rawValue)
      } else {
        // Temp's scroll target includes the WB actions and provenance above
        // its scalar row. That row uses a secondary ID to avoid duplicate IDs.
        if group == .color {
          ColorAccessoryRow(state: state).padding(.horizontal, Self.rowInset).id(Tool.temp.rawValue)
        }
        // Demosaic kernel override (#3413) — a discrete choice that frames
        // what the sharpen/noise sliders below operate on, not one more
        // value to drag, so it sits above the stack rather than taking a
        // tool of its own. Same position ColorAccessoryRow holds in Color.
        if group == .detail {
          DemosaicAccessoryRow(state: state).padding(.horizontal, Self.rowInset)
        }
        ForEach(sliderTools, id: \.self) { tool in
          VStack(spacing: 4) {
            if state.armedTool == tool && state.armedSubParams.count > 1 {
              SubParamRow(state: state)
            }
            LivingSliderRow(state: state, tool: tool)
          }
          .padding(.horizontal, Self.rowInset)
          .id(tool == .temp ? "temperature-slider" : tool.rawValue)
        }
        if group == .light {
          toolSection(.toneCurve) { ToneCurveSection(state: state) }
        }
        if group == .color {
          if state.session.model.blackWhite == .on {
            toolSection(.bwMix) { BlackWhiteMixSection(state: state) }
          } else {
            toolSection(.hsl) { HSLSection(state: state) }
          }
        }
        if group == .effects {
          toolSection(.colorGrade) { ColorGradingPanel(state: state) }
          toolSection(.filmLook) { FilmSection(state: state) }
        }
        if group == .detail {
          toolSection(.lensCorrections) { LensCorrectionsSection(state: state) }
          // Defringe (#3411) — six sub-params and no single primary field,
          // so the living-slider stack above filters it out and this section
          // is its only route inside the inspector, exactly like Lens above.
          toolSection(.defringe) { DefringeSection(state: state) }
          // Manual geometry (#3410) — seven sliders and no single primary
          // field, so the living-slider stack above filters it out and this
          // section is its only route inside the inspector.
          toolSection(.geometry) { GeometrySection(state: state) }
        }
      }
    }
    .padding(.bottom, 12)
  }

  private func sectionTitle(for group: ToolGroup) -> String {
    switch state.armedTool {
    case .toneCurve, .filmLook, .geometry, .mask, .heal:
      return state.armedTool.displayName
    default:
      return group.displayName
    }
  }

  private func toolSection<Content: View>(
    _ tool: Tool, @ViewBuilder content: () -> Content
  ) -> some View {
    VStack(alignment: .leading, spacing: 8) {
      Button {
        state.arm(tool: tool)
      } label: {
        Text(tool.displayName)
          .font(.caption.weight(.semibold))
          .foregroundStyle(ProTokens.textMuted)
          .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
          .contentShape(Rectangle())
      }
      .buttonStyle(.plain)
      .accessibilityLabel(tool.displayName)
      .accessibilityIdentifier("editor-panel-tool-\(tool.rawValue)")
      content()
    }
    .padding(.horizontal, Self.rowInset)
    .id(tool == .temp ? "temperature-slider" : tool.rawValue)
  }

  // MARK: - Modified count helper

  /// How many tools in `group` have a non-neutral value (mirrors the
  /// `isModified` logic in `ToolDockButton`).
  private func modifiedCount(in group: ToolGroup) -> Int {
    Tool.tools(in: group)
      .filter { tool in
        // Film (#2683): counts as modified once a look is chosen,
        // even before Strength (its only sub-param) has moved.
        if tool == .filmLook {
          return !state.session.model.filmLook.isEmpty
        }
        guard tool.isWired else { return false }
        let subs = tool.subParams
        if !subs.isEmpty {
          return subs.contains { sub in
            abs(state.session.model[keyPath: sub.keyPath] - sub.defaultDisplayValue) > 1e-6
          }
        }
        guard ToolValueMapping.displayRange(for: tool) != nil else { return false }
        let v = ToolValueMapping.currentDisplayValue(state.session.model, tool: tool)
        let neutral = ToolValueMapping.defaultDisplayValue(for: tool)
        return abs(v - neutral) > 1e-6
      }
      .count
  }
}
