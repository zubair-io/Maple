// RailEditorTools.swift — the Transit 5.4 tool rail: Light, Color, Effects,
// Detail, Crop, and a More menu with every tool that has no place of its own.

import MapleRender
import MapleUI
import SwiftUI

enum RailEditorTool: String, CaseIterable {
  case light, color, effects, detail, crop, more

  static let extras: [Tool] = [.toneCurve, .filmLook, .geometry, .mask, .heal, .presets]

  var group: ToolGroup? { ToolGroup(rawValue: rawValue) }

  var label: String { group?.displayName ?? rawValue.capitalized }

  var symbol: String {
    switch self {
    case .light: "sun.max"
    case .color: "drop"
    case .effects: "sparkle"
    case .detail: "scope"
    case .crop: "crop"
    case .more: "ellipsis"
    }
  }

  var identifier: String {
    switch self {
    case .crop: "editor-dock-tool-crop"
    case .more: "editor-dock-more"
    default: "editor-dock-group-\(rawValue)"
    }
  }

  /// The one entry that shows as open for `armed`.
  static func open(for armed: Tool) -> RailEditorTool? {
    if armed == .crop { return .crop }
    return extras.contains(armed) ? .more : RailEditorTool(rawValue: armed.group.rawValue)
  }

  /// The tools whose edits mark this entry as changed.
  var tools: [Tool] { Self.toolsByEntry[self] ?? [] }

  private static let toolsByEntry = Dictionary(
    uniqueKeysWithValues: allCases.map { entry in
      (entry, Tool.allCases.filter { open(for: $0) == entry })
    })
}

struct RailEditorTools: View {
  @Bindable var state: EditorState
  let isRow: Bool
  let onPick: (RailEditorTool) -> Void
  let onPickExtra: (Tool) -> Void

  private var open: RailEditorTool? { RailEditorTool.open(for: state.armedTool) }

  var body: some View {
    let arrangement =
      isRow ? AnyLayout(HStackLayout(spacing: 0)) : AnyLayout(VStackLayout(spacing: 0))
    arrangement {
      ForEach(RailEditorTool.allCases, id: \.self) { entry in
        item(entry)
          .accessibilityLabel(entry == .more ? "More tools" : entry.label)
          .accessibilityAddTraits(open == entry ? .isSelected : [])
          .accessibilityIdentifier(entry.identifier)
          .editorSelectionHaptic(isSelected: open == entry)
      }
    }
    .padding(RailEditorLayout.railPadding)
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("editor-tool-dock")
  }

  @ViewBuilder private func item(_ entry: RailEditorTool) -> some View {
    if entry == .more {
      Menu {
        ForEach(RailEditorTool.extras, id: \.self) { tool in
          Button(tool.displayName) { onPickExtra(tool) }
            .accessibilityIdentifier("editor-dock-tool-\(tool.rawValue)")
        }
      } label: {
        face(entry)
      }
      .menuStyle(.button)
      .buttonStyle(.plain)
      .menuIndicator(.hidden)
    } else {
      Button {
        onPick(entry)
      } label: {
        face(entry)
      }
      .buttonStyle(.plain)
    }
  }

  private func face(_ entry: RailEditorTool) -> some View {
    let isOpen = open == entry
    return VStack(spacing: 5) {
      Image(systemName: entry.symbol)
        .font(.system(size: 18))
        .frame(height: 20)
        .foregroundStyle(isOpen ? MuiTokens.active : MuiTokens.textMain)
      Text(entry.label)
        .font(.custom(isOpen ? "Lato-Bold" : "Lato-Regular", size: 12))
        .lineLimit(1)
        .minimumScaleFactor(0.8)
        .foregroundStyle(MuiTokens.textMain)
    }
    .frame(maxWidth: .infinity)
    .frame(height: RailEditorLayout.railItemHeight)
    .overlay(alignment: .bottom) {
      if isOpen {
        Rectangle().fill(MuiTokens.active).frame(height: 2).padding(.horizontal, 14)
          .padding(.bottom, 2)
      }
    }
    .overlay(alignment: .topTrailing) {
      if state.session.hasEdits(among: entry.tools) {
        Circle().fill(MuiTokens.changed)
          .frame(
            width: TransitTokens.Editor.modifiedDot, height: TransitTokens.Editor.modifiedDot
          )
          .padding(.top, 8).padding(.trailing, 6)
      }
    }
    .contentShape(Rectangle())
  }
}
