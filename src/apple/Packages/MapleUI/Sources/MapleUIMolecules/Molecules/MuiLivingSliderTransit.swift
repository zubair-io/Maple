// MuiLivingSliderTransit.swift — how `MuiLivingSlider` looks in Transit: the
// line slider and the phone's tape ruler. Drawing only; the slider owns the
// gestures, keys and accessibility.

import SwiftUI

/// The label and readout above a line slider.
struct MuiSliderLineReadout: View {
  let label: String
  let value: String
  let isModified: Bool

  var body: some View {
    HStack {
      Text(label)
        .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
        .foregroundStyle(MuiTokens.textMain)
        .lineLimit(1)
        .minimumScaleFactor(0.8)
      Spacer(minLength: TransitTokens.space[0])
      Text(value)
        .font(MuiTokens.transitFont(TransitTokens.Typography.value))
        .monospacedDigit()
        .foregroundStyle(
          isModified ? MuiTokens.changed : MuiTokens.textMain.opacity(TransitTokens.ink3))
    }
    .accessibilityHidden(true)
  }
}

struct MuiSliderLine: View {
  static let thumb: CGFloat = 16
  private static let track: CGFloat = 2

  let pct: Double
  let defaultPct: Double
  let isFocused: Bool

  var body: some View {
    GeometryReader { geometry in
      let travel = max(geometry.size.width - Self.thumb, 0)
      let midY = geometry.size.height / 2
      let at = Self.thumb / 2 + travel * pct
      let home = Self.thumb / 2 + travel * defaultPct
      ZStack(alignment: .topLeading) {
        Rectangle()
          .fill(MuiTokens.textMain.opacity(TransitTokens.ink4))
          .frame(width: geometry.size.width, height: Self.track)
          .position(x: geometry.size.width / 2, y: midY)
        Rectangle()
          .fill(MuiTokens.changed)
          .frame(width: abs(at - home), height: Self.track)
          .position(x: (at + home) / 2, y: midY)
        Circle()
          .fill(MuiTokens.overPhotoInk)
          .frame(width: Self.thumb, height: Self.thumb)
          .shadow(color: MuiTokens.overPhotoPlate, radius: 1, y: 0.5)
          .overlay(Circle().strokeBorder(isFocused ? MuiTokens.active : .clear, lineWidth: 2))
          .position(x: at, y: midY)
      }
    }
  }
}

struct MuiSliderTape: View {
  /// How many ruler widths long the scale is.
  static let widths: CGFloat = 3
  private static let gap: CGFloat = 10
  private static let tall = 5
  private static let foot: CGFloat = 6

  let pct: Double
  let defaultPct: Double
  let isFine: Bool

  var body: some View {
    Canvas { context, size in
      let length = size.width * Self.widths
      let start = size.width / 2 - length * pct
      let bottom = size.height - Self.foot
      let ink = { (opacity: Double) in GraphicsContext.Shading.color(MuiTokens.textMain.opacity(opacity)) }
      let tick = { (x: CGFloat, height: CGFloat, width: CGFloat) in
        Path(CGRect(x: x - width / 2, y: bottom - height, width: width, height: height))
      }
      for index in 0...Int(length / Self.gap) {
        let x = start + CGFloat(index) * Self.gap
        guard x >= 0, x <= size.width else { continue }
        let isTall = index.isMultiple(of: Self.tall)
        context.fill(
          tick(x, isTall ? 20 : 10, 1), with: ink(isTall ? TransitTokens.ink2 : TransitTokens.ink4))
      }
      context.fill(tick(start + length * defaultPct, 20, 2), with: ink(TransitTokens.ink1))
      context.fill(
        Path(CGRect(x: size.width / 2 - 1, y: 0, width: 2, height: size.height)),
        with: .color(isFine ? MuiTokens.changed : MuiTokens.active))
    }
  }
}
