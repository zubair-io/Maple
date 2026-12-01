// MuiDragBar.swift — Maple UI Molecules-L1 (unified-component-catalog.md
// §2.1). The tick-marked ruler for scrubbing one value: `MuiLivingSlider`
// in its ruler styles, so the ruler and the slider share one drag, fine
// mode, reset and keyboard contract.

import SwiftUI

public struct MuiDragBar: View {
  public enum Axis: Sendable {
    /// Minimum on the leading end.
    case horizontal
    /// Maximum at the top.
    case vertical
  }

  let label: String
  @Binding var value: Double
  let range: ClosedRange<Double>
  let defaultValue: Double
  let gradient: [Gradient.Stop]?
  let axis: Axis
  let palette: MuiLivingSlider.Palette
  let onFeedback: (MuiSliderFeedback) -> Void
  let onCommit: (() -> Void)?
  let onEditingChanged: ((Bool) -> Void)?

  public init(
    label: String, value: Binding<Double>, range: ClosedRange<Double> = -100...100,
    defaultValue: Double = 0, gradient: [Gradient.Stop]? = nil, axis: Axis = .horizontal,
    palette: MuiLivingSlider.Palette = .tokens,
    onFeedback: @escaping (MuiSliderFeedback) -> Void = { _ in },
    onCommit: (() -> Void)? = nil, onEditingChanged: ((Bool) -> Void)? = nil
  ) {
    self.label = label
    self._value = value
    self.range = range
    self.defaultValue = defaultValue
    self.gradient = gradient
    self.axis = axis
    self.palette = palette
    self.onFeedback = onFeedback
    self.onCommit = onCommit
    self.onEditingChanged = onEditingChanged
  }

  var style: MuiLivingSlider.Style { axis == .vertical ? .verticalDragBar : .dragBar }

  public var body: some View {
    MuiLivingSlider(
      label: label, value: $value, range: range, defaultValue: defaultValue, gradient: gradient,
      style: style, palette: palette, onFeedback: onFeedback, onCommit: onCommit,
      onEditingChanged: onEditingChanged)
  }
}

#Preview("MuiDragBar") {
  struct Demo: View {
    @State private var straighten = 0.0

    var body: some View {
      VStack(spacing: 16) {
        MuiDragBar(label: "Straighten", value: $straighten, range: -45...45)
        MuiDragBar(label: "Locked", value: .constant(-20)).disabled(true)
      }
      .padding()
      .background(MuiTokens.bg)
    }
  }
  return Demo()
}
