// MuiCropToolbar.swift — Maple UI Organisms · Editing surfaces
// (unified-component-catalog.md §4.5). The crop tool's controls (#638):
// aspect-ratio preset chips, a straighten slider and Reset / Done. The crop
// rectangle itself is the editor's overlay over the canvas; this is the
// value strip beside it.

import SwiftUI

public struct MuiCropToolbar: View {
  public struct Preset: Identifiable, Sendable {
    public let id: String
    public let label: String

    public init(id: String, label: String) {
      self.id = id
      self.label = label
    }
  }

  let presets: [Preset]
  let selectedPresetId: String
  @Binding var angle: Double
  let angleRange: ClosedRange<Double>
  let canReset: Bool
  /// Namespaces the accessibility identifiers for the host.
  let idPrefix: String
  let background: Color
  /// Draws the straighten slider as Transit's line, on a row of its own.
  let usesLineSlider: Bool
  let onSelectPreset: (String) -> Void
  let onStraightenEnded: () -> Void
  let onReset: () -> Void
  let onDone: () -> Void

  public init(
    presets: [Preset], selectedPresetId: String, angle: Binding<Double>,
    angleRange: ClosedRange<Double> = -45...45, canReset: Bool, idPrefix: String = "crop",
    background: Color = MuiTokens.bg, usesLineSlider: Bool = false,
    onSelectPreset: @escaping (String) -> Void, onStraightenEnded: @escaping () -> Void = {},
    onReset: @escaping () -> Void, onDone: @escaping () -> Void
  ) {
    self.presets = presets
    self.selectedPresetId = selectedPresetId
    self._angle = angle
    self.angleRange = angleRange
    self.canReset = canReset
    self.idPrefix = idPrefix
    self.background = background
    self.usesLineSlider = usesLineSlider
    self.onSelectPreset = onSelectPreset
    self.onStraightenEnded = onStraightenEnded
    self.onReset = onReset
    self.onDone = onDone
  }

  /// No generated spacing token has these values (4, 8 and 16 are the
  /// nearest).
  private static let chipSpacing: CGFloat = 6
  private static let controlSpacing: CGFloat = 12
  private static let rowInset: CGFloat = 2

  public var body: some View {
    VStack(spacing: MuiTokens.spacingSm) {
      aspectChips
      if usesLineSlider {
        lineSlider
        HStack(spacing: Self.controlSpacing) {
          Spacer(minLength: 0)
          resetButton
          doneButton
        }
      } else {
        HStack(spacing: Self.controlSpacing) {
          straightenSlider
          resetButton
          doneButton
        }
      }
    }
    .padding(.horizontal, MuiTokens.spacingMd)
    .padding(.vertical, Self.chipSpacing)
    .frame(maxWidth: .infinity)
    .background(background)
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("\(idPrefix)-toolbar")
  }

  // MARK: - Aspect presets

  private var aspectChips: some View {
    ScrollView(.horizontal, showsIndicators: false) {
      HStack(spacing: Self.chipSpacing) {
        ForEach(presets) { preset in
          aspectChip(preset)
        }
      }
      .padding(.horizontal, Self.rowInset)
    }
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("\(idPrefix)-aspect-row")
  }

  private func aspectChip(_ preset: Preset) -> some View {
    let selected = selectedPresetId == preset.id
    return Button {
      onSelectPreset(preset.id)
    } label: {
      Text(preset.label)
        .font(.system(size: 12, weight: selected ? .semibold : .regular))
        .foregroundStyle(selected ? MuiTokens.primary : MuiTokens.textMain)
        .padding(.horizontal, Self.controlSpacing)
        .padding(.vertical, Self.chipSpacing)
        .background(
          RoundedRectangle(cornerRadius: MuiTokens.radiusSm)
            .fill(selected ? MuiTokens.primary.opacity(0.15) : MuiTokens.surfaceAlt)
        )
        .overlay(
          RoundedRectangle(cornerRadius: MuiTokens.radiusSm)
            .stroke(selected ? MuiTokens.primary : MuiTokens.border, lineWidth: 0.5)
        )
        .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel("Aspect \(preset.label)")
    .accessibilityAddTraits(selected ? .isSelected : [])
    .accessibilityIdentifier("\(idPrefix)-aspect-\(preset.id)")
  }

  // MARK: - Straighten

  private var lineSlider: some View {
    MuiLivingSlider(
      label: "Straighten", value: $angle, range: angleRange, isBipolar: true,
      displayValue: Self.angleLabel(angle), style: .line, onCommit: onStraightenEnded
    )
    .accessibilityIdentifier("\(idPrefix)-straighten")
  }

  private var straightenSlider: some View {
    HStack(spacing: MuiTokens.spacingSm) {
      MuiIcon(name: "angle", size: .xs)
        .font(.system(size: 12))
        .foregroundStyle(MuiTokens.textMuted)
      Slider(
        value: $angle,
        in: angleRange,
        onEditingChanged: { editing in
          if !editing { onStraightenEnded() }
        }
      )
      .accessibilityLabel("Straighten")
      .accessibilityValue(Text(Self.angleLabel(angle)))
      .accessibilityIdentifier("\(idPrefix)-straighten")
      Text(Self.angleLabel(angle))
        .font(.system(size: 11, weight: .medium))
        .foregroundStyle(MuiTokens.textMuted)
        .monospacedDigit()
        .frame(width: 44, alignment: .trailing)
    }
    .frame(maxWidth: .infinity)
  }

  static func angleLabel(_ angle: Double) -> String {
    String(format: "%.1f°", angle)
  }

  // MARK: - Reset / Done

  private var resetButton: some View {
    Button {
      onReset()
    } label: {
      Text("Reset")
        .font(.system(size: 12, weight: .medium))
        .foregroundStyle(canReset ? MuiTokens.textMain : MuiTokens.textMuted)
    }
    .buttonStyle(.plain)
    .disabled(!canReset)
    .accessibilityLabel("Reset crop")
    .accessibilityIdentifier("\(idPrefix)-reset")
  }

  private var doneButton: some View {
    Button {
      onDone()
    } label: {
      Text("Done")
        .font(.system(size: 12, weight: .semibold))
        .foregroundStyle(MuiTokens.primary)
    }
    .buttonStyle(.plain)
    .accessibilityLabel("Done cropping")
    .accessibilityIdentifier("\(idPrefix)-done")
  }
}

#Preview("MuiCropToolbar") {
  struct Demo: View {
    @State private var aspect = "16:9"
    @State private var angle = 4.0

    var body: some View {
      MuiCropToolbar(
        presets: ["free", "1:1", "4:5", "16:9"].map { MuiCropToolbar.Preset(id: $0, label: $0) },
        selectedPresetId: aspect, angle: $angle, canReset: angle != 0,
        onSelectPreset: { aspect = $0 }, onReset: { angle = 0 }, onDone: {})
    }
  }
  return Demo()
}
