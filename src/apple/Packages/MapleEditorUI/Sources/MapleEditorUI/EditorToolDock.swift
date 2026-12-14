// EditorToolDock.swift — the tool dock bound to the edit (#3252).
//
// The dock itself is Maple UI's. This lists the four tool groups and the
// tools that have no slider of their own, says which is selected and which
// hold an edit, and arms a group or a tool when one is tapped.

import MapleRender
import MapleTheme
import MapleUI
import SwiftUI

public struct EditorToolDock: View {
  @Bindable var state: EditorState
  var onPresetsTap: () -> Void = {}
  let horizontal: Bool
  var onGroupTap: (ToolGroup) -> Void = { _ in }

  public init(
    state: EditorState,
    onPresetsTap: @escaping () -> Void = {},
    horizontal: Bool,
    onGroupTap: @escaping (ToolGroup) -> Void = { _ in }
  ) {
    self.state = state
    self.onPresetsTap = onPresetsTap
    self.horizontal = horizontal
    self.onGroupTap = onGroupTap
  }

  @State private var haptics = EditorHapticPulse()

  static let palette = MuiToolDockPalette(
    dock: ProTokens.bg.opacity(ProGlass.opacity), button: ProTokens.panel,
    border: ProTokens.border, icon: ProTokens.text, label: ProTokens.textMuted)

  /// The tools the dock reaches directly. Curve, Film and Geometry have no
  /// primary field, so the group's slider stack leaves them out and the dock
  /// is their route; Mask and Heal are edited through their own panels; and
  /// Presets also opens its sheet.
  private static let dockTools: [Tool] = [
    .crop, .toneCurve, .filmLook, .geometry, .mask, .presets, .heal,
  ]

  private var entries: [MuiToolDockEntry] {
    let groups = ToolGroup.allCases.map { group in
      MuiToolDockEntry.item(
        MuiToolDockItem(
          id: Self.groupID(group), label: group.displayName,
          isSelected: state.armedGroup == group, isModified: state.session.hasEdits(in: group),
          identifier: "editor-dock-group-\(group.rawValue)"))
    }
    let tools = Self.dockTools.map { tool in
      MuiToolDockEntry.item(
        MuiToolDockItem(
          id: Self.toolID(tool), label: tool.displayName,
          isSelected: state.armedTool == tool, isModified: state.session.hasEdits(tool),
          identifier: "editor-dock-tool-\(tool.rawValue)"))
    }
    return groups + [.divider] + tools
  }

  private static func groupID(_ group: ToolGroup) -> String { "group-\(group.rawValue)" }
  private static func toolID(_ tool: Tool) -> String { "tool-\(tool.rawValue)" }

  private func group(for id: String) -> ToolGroup? {
    ToolGroup.allCases.first { Self.groupID($0) == id }
  }

  private func tool(for id: String) -> Tool? {
    Self.dockTools.first { Self.toolID($0) == id }
  }

  public var body: some View {
    MuiToolDock(
      entries: entries, horizontal: horizontal, palette: Self.palette,
      identifier: "editor-tool-dock", onSelect: select,
      onBecameSelected: { _ in haptics.play(.selection) }
    ) { item in
      if let group = group(for: item.id) {
        MuiToolDockSymbol(name: group.dockSymbol)
      } else if let tool = tool(for: item.id) {
        ToolGlyph.icon(for: tool, size: 16)
      }
    }
    .animation(MapleTokens.Motion.groupSwap, value: state.armedGroup)
    .editorHaptics(haptics)
  }

  private func select(_ id: String) {
    if let group = group(for: id) {
      withAnimation(MapleTokens.Motion.groupSwap) { state.arm(group: group) }
      onGroupTap(group)
    } else if let tool = tool(for: id) {
      state.arm(tool: tool)
      if tool == .presets { onPresetsTap() }
    }
  }
}

extension ToolGroup {
  public var dockSymbol: String {
    switch self {
    case .light: "sun.max"
    case .color: "paintpalette"
    case .effects: "sparkles"
    case .detail: "camera.aperture"
    }
  }
}
