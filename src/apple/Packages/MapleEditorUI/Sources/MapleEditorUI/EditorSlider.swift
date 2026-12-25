import MapleRender
import MapleTheme
import MapleUI
import SwiftUI

extension EnvironmentValues {
  /// How the editor's plain sliders look. One with a gradient keeps the
  /// capsule track that shows it.
  @Entry var editorSliderStyle: MuiLivingSlider.Style = .living
}

/// The shared slider in the editor's palette, with the editor's haptics.
public struct EditorSlider: View {
  @Environment(\.editorSliderStyle) private var plainStyle
  let label: String
  @Binding var value: Double
  let range: ClosedRange<Double>
  let isBipolar: Bool
  let defaultValue: Double
  let gradientStops: [GradientStop]?
  let displayValue: String?
  let style: MuiLivingSlider.Style
  public let onEditingChanged: ((Bool) -> Void)?
  let onCommit: (() -> Void)?

  @State private var haptics = EditorHapticPulse()

  static let palette = MuiLivingSlider.Palette(
    track: ProTokens.border, trackHi: ProTokens.borderHi, label: ProTokens.textMuted,
    value: ProTokens.textDim)

  public init(
    label: String, value: Binding<Double>, range: ClosedRange<Double>,
    isBipolar: Bool = false, defaultValue: Double = 0,
    gradient: [GradientStop]? = nil, displayValue: String? = nil,
    style: MuiLivingSlider.Style = .living,
    onCommit: (() -> Void)? = nil, onEditingChanged: ((Bool) -> Void)? = nil
  ) {
    self.label = label
    self._value = value
    self.range = range
    self.isBipolar = isBipolar
    self.defaultValue = defaultValue
    self.gradientStops = gradient
    self.displayValue = displayValue
    self.style = style
    self.onEditingChanged = onEditingChanged
    self.onCommit = onCommit
  }

  private var shownStyle: MuiLivingSlider.Style {
    style == .living && gradientStops == nil ? plainStyle : style
  }

  public var body: some View {
    MuiLivingSlider(
      label: label, value: $value, range: range, isBipolar: isBipolar, defaultValue: defaultValue,
      gradient: gradientStops?.map {
        Gradient.Stop(color: Color(red: $0.r, green: $0.g, blue: $0.b), location: $0.t)
      },
      displayValue: displayValue, style: shownStyle, palette: Self.palette,
      onFeedback: { haptics.play(EditorHaptic($0)) },
      onCommit: onCommit, onEditingChanged: onEditingChanged
    )
    .editorHaptics(haptics)
  }
}
