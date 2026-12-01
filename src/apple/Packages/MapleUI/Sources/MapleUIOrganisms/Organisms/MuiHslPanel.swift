// MuiHslPanel.swift — Maple UI Organisms · Inspectors & panels
// (unified-component-catalog.md §4.3). The HSL colour mixer's surface
// (#274): a mode switch, a row of band swatches naming the selected band,
// and the host's controls for that band below.
//
//   ┌────────────────────────────────────────────────┐
//   │  [ 8-Band Mixer • ]      [ Color Curves ]      │  ← modes
//   │  ● ● ● ● ● ● ● ●                        RED    │  ← band swatches
//   │  (the host's sliders for the selected band)    │
//   └────────────────────────────────────────────────┘
//
// The host draws the controls, so it can show three sliders for a band or
// swap in another surface for a mode that has no bands.

import SwiftUI

public struct MuiHslPanelMode: Identifiable, Sendable {
  public let id: String
  public let label: String
  public let isSelected: Bool
  public let isModified: Bool
  public let identifier: String

  public init(id: String, label: String, isSelected: Bool, isModified: Bool, identifier: String) {
    self.id = id
    self.label = label
    self.isSelected = isSelected
    self.isModified = isModified
    self.identifier = identifier
  }
}

public struct MuiHslPanelBand: Identifiable, Sendable {
  public let id: String
  public let label: String
  public let swatch: Color
  public let isModified: Bool

  public init(id: String, label: String, swatch: Color, isModified: Bool) {
    self.id = id
    self.label = label
    self.swatch = swatch
    self.isModified = isModified
  }
}

public struct MuiHslPanel<Controls: View>: View {
  let modes: [MuiHslPanelMode]
  /// Empty for a mode that has no bands; the swatch row is then left out.
  let bands: [MuiHslPanelBand]
  let selectedBandId: String?
  /// Namespaces the accessibility identifiers for the host.
  let idPrefix: String
  let onSelectMode: (String) -> Void
  let onSelectBand: (String) -> Void
  let controls: Controls

  public init(
    modes: [MuiHslPanelMode] = [], bands: [MuiHslPanelBand], selectedBandId: String?,
    idPrefix: String = "hsl", onSelectMode: @escaping (String) -> Void = { _ in },
    onSelectBand: @escaping (String) -> Void, @ViewBuilder controls: () -> Controls
  ) {
    self.modes = modes
    self.bands = bands
    self.selectedBandId = selectedBandId
    self.idPrefix = idPrefix
    self.onSelectMode = onSelectMode
    self.onSelectBand = onSelectBand
    self.controls = controls()
  }

  /// No generated spacing token has this value (4 and 8 are the nearest).
  private var chipSpacing: CGFloat { 6 }

  public var body: some View {
    VStack(alignment: .leading, spacing: MuiTokens.spacingSm) {
      if !modes.isEmpty { modeSwitch }
      if !bands.isEmpty { bandChips }
      controls
    }
    .frame(maxWidth: .infinity, alignment: .leading)
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("\(idPrefix)-section")
  }

  // MARK: - Mode switch

  private var modeSwitch: some View {
    HStack(spacing: MuiTokens.spacingXs) {
      ForEach(modes) { mode in
        modeChip(mode)
      }
    }
  }

  private func modeChip(_ mode: MuiHslPanelMode) -> some View {
    Button {
      onSelectMode(mode.id)
    } label: {
      HStack(spacing: MuiTokens.spacingXs) {
        Text(mode.label)
          .font(.system(size: 10, weight: mode.isSelected ? .semibold : .regular))
          .foregroundStyle(mode.isSelected ? MuiTokens.primary : MuiTokens.textMuted)
        if mode.isModified {
          Circle()
            .fill(MuiTokens.primary)
            .frame(width: 4, height: 4)
        }
      }
      .frame(maxWidth: .infinity)
      .padding(.vertical, MuiTokens.spacingXs)
      .background(
        RoundedRectangle(cornerRadius: MuiTokens.radiusSm, style: .continuous)
          .fill(mode.isSelected ? MuiTokens.primary.opacity(0.15) : Color.clear)
      )
      .overlay(
        RoundedRectangle(cornerRadius: MuiTokens.radiusSm, style: .continuous)
          .stroke(mode.isSelected ? MuiTokens.primary : MuiTokens.border, lineWidth: 0.5)
      )
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel(mode.label)
    .accessibilityAddTraits(mode.isSelected ? .isSelected : [])
    .accessibilityIdentifier(mode.identifier)
  }

  // MARK: - Band chips

  private var bandChips: some View {
    HStack(spacing: chipSpacing) {
      ForEach(bands) { band in
        bandChip(band)
      }
      Spacer(minLength: chipSpacing)
      Text((bands.first { $0.id == selectedBandId }?.label ?? "").uppercased())
        .font(.system(size: 9, weight: .semibold))
        .tracking(0.6)
        .foregroundStyle(MuiTokens.textMuted)
        .lineLimit(1)
    }
    .accessibilityIdentifier("\(idPrefix)-bands")
  }

  /// One circular band swatch. Selected state gets a primary ring; a band
  /// with any non-default field gets a filled dot below it.
  private func bandChip(_ band: MuiHslPanelBand) -> some View {
    let isSelected = band.id == selectedBandId
    return Button {
      onSelectBand(band.id)
    } label: {
      VStack(spacing: 3) {
        Circle()
          .fill(band.swatch)
          .frame(width: 18, height: 18)
          .overlay(
            Circle().stroke(
              isSelected ? MuiTokens.primary : MuiTokens.border,
              lineWidth: isSelected ? 2 : 0.5
            )
          )
        Circle()
          .fill(band.isModified ? MuiTokens.primary : Color.clear)
          .frame(width: 3, height: 3)
      }
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel(band.label)
    .accessibilityAddTraits(isSelected ? .isSelected : [])
    .accessibilityIdentifier("\(idPrefix)-band-\(band.id)")
  }
}

#Preview("MuiHslPanel") {
  struct Demo: View {
    @State private var active = "red"
    @State private var hue = 10.0

    var body: some View {
      MuiHslPanel(
        bands: [("red", Color.red), ("green", Color.green), ("blue", Color.blue)].map {
          MuiHslPanelBand(id: $0.0, label: $0.0.capitalized, swatch: $0.1, isModified: $0.0 == "red")
        },
        selectedBandId: active, onSelectBand: { active = $0 }
      ) {
        MuiLivingSlider(label: "Hue", value: $hue, range: -100...100, isBipolar: true)
      }
      .frame(width: 280)
      .padding()
      .background(MuiTokens.bg)
    }
  }
  return Demo()
}
