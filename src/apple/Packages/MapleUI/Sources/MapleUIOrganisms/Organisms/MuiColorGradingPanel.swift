// MuiColorGradingPanel.swift — Maple UI Organisms · Inspectors & panels
// (unified-component-catalog.md §4.3). The colour grading surface (#275):
// a two-column grid of zones, each a title over a colour wheel over the
// host's luminance control, with the host's remaining controls underneath.
//
// The host supplies the luminance control of each zone and the controls
// below the grid, so the panel holds no model or range types.

import SwiftUI

public struct MuiColorGradingZone: Identifiable {
  public let id: String
  public let title: String
  public let hue: Binding<Double>
  public let saturation: Binding<Double>

  public init(id: String, title: String, hue: Binding<Double>, saturation: Binding<Double>) {
    self.id = id
    self.title = title
    self.hue = hue
    self.saturation = saturation
  }
}

public struct MuiColorGradingPanel<Luminance: View, Controls: View>: View {
  let zones: [MuiColorGradingZone]
  /// The tighter arrangement, with smaller wheels, for a phone.
  let compact: Bool
  let titleColor: Color
  /// Namespaces the accessibility identifiers for the host.
  let idPrefix: String
  /// Called once before a wheel's first change, and once when it ends.
  let onWheelCommit: () -> Void
  let onWheelEnd: () -> Void
  let luminance: (MuiColorGradingZone) -> Luminance
  let controls: Controls

  public init(
    zones: [MuiColorGradingZone], compact: Bool = false, titleColor: Color = MuiTokens.textMuted,
    idPrefix: String = "color-grading", onWheelCommit: @escaping () -> Void = {},
    onWheelEnd: @escaping () -> Void = {},
    @ViewBuilder luminance: @escaping (MuiColorGradingZone) -> Luminance,
    @ViewBuilder controls: () -> Controls
  ) {
    self.zones = zones
    self.compact = compact
    self.titleColor = titleColor
    self.idPrefix = idPrefix
    self.onWheelCommit = onWheelCommit
    self.onWheelEnd = onWheelEnd
    self.luminance = luminance
    self.controls = controls()
  }

  private var wheelSize: CGFloat { compact ? 72 : 96 }
  private var gridSpacing: CGFloat { compact ? 10 : 14 }

  private var columns: [GridItem] {
    [GridItem(.flexible(), spacing: gridSpacing), GridItem(.flexible(), spacing: gridSpacing)]
  }

  public var body: some View {
    VStack(alignment: .leading, spacing: compact ? 10 : 14) {
      LazyVGrid(columns: columns, spacing: compact ? 10 : MuiTokens.spacingMd) {
        ForEach(zones) { zone in
          zoneCell(zone)
        }
      }
      controls
    }
    .padding(.vertical, MuiTokens.spacingXs)
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("\(idPrefix)-panel")
  }

  private func zoneCell(_ zone: MuiColorGradingZone) -> some View {
    VStack(spacing: compact ? MuiTokens.spacingXs : MuiTokens.spacingSm) {
      Text(zone.title.uppercased())
        .font(.system(size: 9, weight: .semibold))
        .tracking(0.6)
        .foregroundStyle(titleColor)

      MuiColorWheel(
        label: "\(zone.title) colour wheel",
        hue: zone.hue,
        saturation: zone.saturation,
        onCommit: onWheelCommit,
        onEnd: onWheelEnd
      )
      .frame(width: wheelSize, height: wheelSize)
      .padding(MuiTokens.spacingXs)

      luminance(zone)
    }
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("\(idPrefix)-zone-\(zone.title.lowercased())")
  }
}

#Preview("MuiColorGradingPanel") {
  struct Demo: View {
    @State private var hues = [210.0, 0, 40, 0]
    @State private var saturations = [20.0, 0, 30, 0]
    @State private var luminances = [0.0, 0, 0, 0]
    @State private var balance = 0.0

    var body: some View {
      let titles = ["Shadows", "Midtones", "Highlights", "Global"]
      MuiColorGradingPanel(
        zones: titles.indices.map {
          MuiColorGradingZone(
            id: "\($0)", title: titles[$0], hue: $hues[$0], saturation: $saturations[$0])
        },
        luminance: { zone in
          MuiLivingSlider(
            label: "Lum", value: $luminances[Int(zone.id) ?? 0], range: -100...100, isBipolar: true)
        },
        controls: {
          MuiLivingSlider(label: "Balance", value: $balance, range: -100...100, isBipolar: true)
        }
      )
      .frame(width: 320)
      .padding()
      .background(MuiTokens.bg)
    }
  }
  return Demo()
}
