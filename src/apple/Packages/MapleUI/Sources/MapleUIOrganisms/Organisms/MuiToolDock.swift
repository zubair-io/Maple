// MuiToolDock.swift — Maple UI Organisms · Navigation
// (unified-component-catalog.md §4). The editor's tools as one scrolling
// rail (#3252): horizontal along a bottom inspector, vertical beside a
// trailing one. The entry order, selection, actions and accessibility
// identifiers agree in both.
//
// The host draws each icon, so a tool with its own glyph and a group with a
// symbol name sit in the same dock.

import SwiftUI

public struct MuiToolDockItem: Identifiable, Sendable {
  public let id: String
  public let label: String
  public let isSelected: Bool
  /// Shows the dot that marks a tool or group holding an edit.
  public let isModified: Bool
  public let identifier: String

  public init(
    id: String, label: String, isSelected: Bool, isModified: Bool = false, identifier: String
  ) {
    self.id = id
    self.label = label
    self.isSelected = isSelected
    self.isModified = isModified
    self.identifier = identifier
  }
}

public enum MuiToolDockEntry: Sendable {
  case item(MuiToolDockItem)
  case divider
}

/// The colours a host's theme may replace.
public struct MuiToolDockPalette: Sendable {
  let dock: Color
  let button: Color
  let border: Color
  let icon: Color
  let label: Color

  public init(dock: Color, button: Color, border: Color, icon: Color, label: Color) {
    self.dock = dock
    self.button = button
    self.border = border
    self.icon = icon
    self.label = label
  }

  public static let tokens = MuiToolDockPalette(
    dock: MuiTokens.surface, button: MuiTokens.surfaceAlt, border: MuiTokens.border,
    icon: MuiTokens.textMain, label: MuiTokens.textMuted)
}

public struct MuiToolDock<Icon: View>: View {
  let entries: [MuiToolDockEntry]
  let horizontal: Bool
  let palette: MuiToolDockPalette
  let identifier: String
  let onSelect: (String) -> Void
  /// Called when an item becomes the selected one, however it got there.
  let onBecameSelected: (String) -> Void
  let icon: (MuiToolDockItem) -> Icon

  public init(
    entries: [MuiToolDockEntry], horizontal: Bool, palette: MuiToolDockPalette = .tokens,
    identifier: String = "tool-dock", onSelect: @escaping (String) -> Void,
    onBecameSelected: @escaping (String) -> Void = { _ in },
    @ViewBuilder icon: @escaping (MuiToolDockItem) -> Icon
  ) {
    self.entries = entries
    self.horizontal = horizontal
    self.palette = palette
    self.identifier = identifier
    self.onSelect = onSelect
    self.onBecameSelected = onBecameSelected
    self.icon = icon
  }

  private var arrangement: AnyLayout {
    horizontal
      ? AnyLayout(HStackLayout(spacing: MuiTokens.spacingXs))
      : AnyLayout(VStackLayout(spacing: MuiTokens.spacingXs))
  }

  public var body: some View {
    ScrollView(horizontal ? .horizontal : .vertical, showsIndicators: false) {
      arrangement {
        ForEach(Array(entries.enumerated()), id: \.offset) { _, entry in
          switch entry {
          case .item(let item):
            MuiToolDockButton(
              item: item, palette: palette, onSelect: onSelect,
              onBecameSelected: onBecameSelected, icon: icon(item))
          case .divider:
            Rectangle()
              .fill(palette.border)
              .frame(width: horizontal ? 1 : 40, height: horizontal ? 40 : 1)
              .padding(MuiTokens.spacingXs)
          }
        }
      }
      .padding(horizontal ? .horizontal : .vertical, 10)
    }
    .frame(width: horizontal ? nil : 64, height: horizontal ? 72 : nil)
    .frame(maxWidth: horizontal ? .infinity : nil, maxHeight: horizontal ? nil : 520)
    .background(palette.dock, in: RoundedRectangle(cornerRadius: 14))
    .accessibilityElement(children: .contain)
    .accessibilityLabel("Editor tools")
    .accessibilityIdentifier(identifier)
  }
}

/// A symbol-name icon at the dock's size, for a host with no glyph of its own.
public struct MuiToolDockSymbol: View {
  let name: String

  public init(name: String) {
    self.name = name
  }

  public var body: some View {
    MuiIcon(name: name, size: .xs)
      .font(.system(size: 14, weight: .regular))
  }
}

private struct MuiToolDockButton<Icon: View>: View {
  let item: MuiToolDockItem
  let palette: MuiToolDockPalette
  let onSelect: (String) -> Void
  let onBecameSelected: (String) -> Void
  let icon: Icon

  /// The selected fill is the primary colour at this alpha (0x28 of 0xFF).
  private static var selectedFill: Color { MuiTokens.primary.opacity(40.0 / 255.0) }

  var body: some View {
    Button {
      onSelect(item.id)
    } label: {
      VStack(spacing: MuiTokens.spacingXs) {
        ZStack {
          Circle()
            .fill(item.isSelected ? Self.selectedFill : palette.button)
            .overlay(
              Circle().stroke(
                item.isSelected ? MuiTokens.primary : palette.border,
                lineWidth: 0.5
              )
            )
            .frame(width: 36, height: 36)

          icon
            .foregroundStyle(item.isSelected ? MuiTokens.primary : palette.icon)

          if item.isModified {
            Circle()
              .fill(MuiTokens.primary)
              .frame(width: 5, height: 5)
              .offset(x: 12, y: 12)
          }
        }
        Text(item.label)
          .font(.system(size: 9, weight: item.isSelected ? .semibold : .regular))
          .foregroundStyle(item.isSelected ? MuiTokens.primary : palette.label)
          .lineLimit(1)
          .minimumScaleFactor(0.8)
      }
      .frame(width: 52)
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel(item.label)
    .accessibilityAddTraits(item.isSelected ? .isSelected : [])
    .accessibilityIdentifier(item.identifier)
    .onChange(of: item.isSelected) { _, selected in
      if selected { onBecameSelected(item.id) }
    }
  }
}

#Preview("MuiToolDock") {
  struct Demo: View {
    @State private var active = "crop"
    let horizontal: Bool

    var body: some View {
      let symbols = ["light": "sun.max", "color": "paintpalette", "crop": "crop"]
      MuiToolDock(
        entries: [
          .item(item("light", "Light")), .item(item("color", "Color")), .divider,
          .item(item("crop", "Crop")),
        ],
        horizontal: horizontal, onSelect: { active = $0 }
      ) { item in
        MuiToolDockSymbol(name: symbols[item.id] ?? "circle")
      }
    }

    private func item(_ id: String, _ label: String) -> MuiToolDockItem {
      MuiToolDockItem(
        id: id, label: label, isSelected: id == active, isModified: id == "light",
        identifier: "dock-\(id)")
    }
  }
  return HStack(alignment: .top, spacing: 16) {
    Demo(horizontal: false)
    Demo(horizontal: true)
  }
  .padding()
  .background(MuiTokens.bg)
}
