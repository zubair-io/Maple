// ToneCurveCaption.swift — the small text around the tone curve plot.

import MapleTheme
import SwiftUI

extension View {
  /// Quiet text, larger and brighter where it sits on the rail's panel.
  func toneCurveCaption(_ color: Color = ProTokens.textDim, weight: Font.Weight = .regular)
    -> some View
  {
    modifier(ToneCurveCaption(color: color, weight: weight))
  }
}

private struct ToneCurveCaption: ViewModifier {
  let color: Color
  let weight: Font.Weight
  @Environment(\.editorArrangement) private var arrangement

  func body(content: Content) -> some View {
    let onRail = arrangement == .rail
    content
      .font(.system(size: onRail ? 11 : 9, weight: weight).monospacedDigit())
      .foregroundStyle(onRail && color == ProTokens.textDim ? ProTokens.textMuted : color)
      .lineLimit(1)
  }
}
