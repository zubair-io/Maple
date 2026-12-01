// MuiColorWheel.swift — Maple UI Molecules-L1 (unified-component-catalog.md
// §2.1). One hue/saturation colour wheel with a draggable puck (#275).
//
// SwiftUI gesture host over the pure geometry in `MuiColorWheelMath`: no
// puck-position ↔ (hue, saturation) math lives in this file, only layout +
// gesture wiring.
//
// Visual: an `AngularGradient` hue ring (full saturation/brightness) under a
// centre-out white→transparent `RadialGradient` (full white at the centre
// reads as "no tint", fading to the ring's hue toward the rim) plus a
// draggable puck tinted to the current (hue, saturation).
//
// Gesture: `DragGesture(minimumDistance: 0)` writes (hue, saturation) into
// the caller's bindings on every change, calling `onCommit` ONCE at gesture
// START (before the first mutation) so a caller that snapshots for undo
// captures the pre-drag state, and `onEnd` once when the drag finishes.
//
// Accessibility: arrow keys nudge hue (left/right) and saturation (up/down)
// via `MuiColorWheelMath.nudge`, each step bracketed by `onCommit` and
// `onEnd` like a drag. `accessibilityAdjustableAction` gives VoiceOver users
// the same nudge on a horizontal swipe.

import SwiftUI

/// A hue/saturation pair, for callers that keep the two together.
public struct MuiColorWheelValue: Equatable, Sendable {
  /// Degrees, `[0, 360)`.
  public var hue: Double
  /// `[0, 100]`.
  public var saturation: Double

  public init(hue: Double, saturation: Double) {
    self.hue = hue
    self.saturation = saturation
  }
}

public struct MuiColorWheel: View {
  /// Accessibility label, e.g. "Shadows colour wheel".
  let label: String
  @Binding var hue: Double
  @Binding var saturation: Double
  let disabled: Bool
  /// Called once per gesture / per discrete nudge, BEFORE the mutation —
  /// the caller's undo snapshot boundary.
  let onCommit: () -> Void
  let onEnd: () -> Void

  public init(
    label: String, hue: Binding<Double>, saturation: Binding<Double>, disabled: Bool = false,
    onCommit: @escaping () -> Void = {}, onEnd: @escaping () -> Void = {}
  ) {
    self.label = label
    self._hue = hue
    self._saturation = saturation
    self.disabled = disabled
    self.onCommit = onCommit
    self.onEnd = onEnd
  }

  /// True once this gesture has already fired `onCommit()` — reset on
  /// `.onEnded` so the NEXT drag commits again exactly once.
  @State private var hasCommittedThisDrag = false
  @GestureState private var dragGestureActive = false
  @FocusState private var isFocused: Bool

  private static let disabledOpacity = 0.45

  private var puckColor: Color {
    Color(hue: hue / 360.0, saturation: saturation / 100.0, brightness: 1.0)
  }

  public var body: some View {
    GeometryReader { geo in
      let side = min(geo.size.width, geo.size.height)
      let position = MuiColorWheelMath.position(hue: hue, saturation: saturation)

      ZStack {
        hueRing
        saturationFade(side: side)
        puck(side: side, position: position)
      }
      .frame(width: side, height: side)
      .contentShape(Circle())
      .gesture(dragGesture(side: side))
      .focusable(!disabled)
      .focused($isFocused)
      .onKeyPress(.leftArrow) {
        nudge(dx: -1, dy: 0)
        return .handled
      }
      .onKeyPress(.rightArrow) {
        nudge(dx: 1, dy: 0)
        return .handled
      }
      .onKeyPress(.upArrow) {
        nudge(dx: 0, dy: 1)
        return .handled
      }
      .onKeyPress(.downArrow) {
        nudge(dx: 0, dy: -1)
        return .handled
      }
    }
    .aspectRatio(1, contentMode: .fit)
    .onChange(of: dragGestureActive) { old, new in
      if old && !new { endDrag() }
    }
    .onDisappear { endDrag() }
    .opacity(disabled ? Self.disabledOpacity : 1)
    .accessibilityElement(children: .ignore)
    .accessibilityLabel(label)
    .accessibilityValue(
      "Hue \(Int(hue.rounded())) degrees, saturation \(Int(saturation.rounded())) percent"
    )
    .accessibilityAdjustableAction { direction in
      switch direction {
      case .increment: nudge(dx: 1, dy: 0)
      case .decrement: nudge(dx: -1, dy: 0)
      @unknown default: break
      }
    }
  }

  // MARK: - Layers

  /// `AngularGradient` sweeps CLOCKWISE from 3 o'clock, but
  /// `MuiColorWheelMath` reads the puck angle COUNTER-clockwise from the
  /// same origin (it negates `dy` for SwiftUI's downward y). Feeding the
  /// stops in DESCENDING hue order flips the visual sweep to match, so the
  /// colour the user drags onto is the hue the model receives — without it,
  /// the bottom of the wheel paints green while the geometry there reports
  /// 270° (purple). The web wheel gets the same result from
  /// `conic-gradient(from -90deg, …)` with descending stops.
  private var hueRing: some View {
    let stops = stride(from: 0.0, through: 360.0, by: 30.0).map {
      Color(hue: (360.0 - $0) / 360.0, saturation: 1, brightness: 1)
    }
    return AngularGradient(gradient: Gradient(colors: stops), center: .center)
      .clipShape(Circle())
  }

  /// `RadialGradient`'s radii are absolute points, not frame-relative,
  /// so `side` (the wheel's rendered diameter) is threaded in to make
  /// the fade reach exactly the rim regardless of layout size.
  private func saturationFade(side: CGFloat) -> some View {
    RadialGradient(
      colors: [.white, .white.opacity(0)],
      center: .center,
      startRadius: 0,
      endRadius: side / 2
    )
    .clipShape(Circle())
  }

  private func puck(side: CGFloat, position: MuiColorWheelMath.Position) -> some View {
    let diameter: CGFloat = 18
    return Circle()
      .fill(puckColor)
      .frame(width: diameter, height: diameter)
      .overlay(Circle().stroke(Color.white, lineWidth: 2))
      .shadow(color: .black.opacity(0.45), radius: 1.5, x: 0, y: 0.5)
      .position(x: CGFloat(position.x) * side, y: CGFloat(position.y) * side)
  }

  // MARK: - Gesture

  private func dragGesture(side: CGFloat) -> some Gesture {
    DragGesture(minimumDistance: 0)
      .updating($dragGestureActive) { _, active, _ in active = true }
      .onChanged { value in
        guard !disabled else { return }
        if !hasCommittedThisDrag {
          onCommit()
          hasCommittedThisDrag = true
        }
        updateDrag(location: value.location, side: side)
      }
      .onEnded { value in
        if hasCommittedThisDrag { updateDrag(location: value.location, side: side) }
        endDrag()
      }
  }

  private func updateDrag(location: CGPoint, side: CGFloat) {
    guard side > 0 else { return }
    let position = MuiColorWheelMath.Position(
      x: Double(location.x / side), y: Double(location.y / side)
    )
    let result = MuiColorWheelMath.hueSaturation(at: position)
    if hue != result.hue { hue = result.hue }
    if saturation != result.saturation { saturation = result.saturation }
  }

  private func endDrag() {
    guard hasCommittedThisDrag else { return }
    hasCommittedThisDrag = false
    onEnd()
  }

  // MARK: - Keyboard nudge

  private func nudge(dx: Int, dy: Int) {
    guard !disabled else { return }
    onCommit()
    let result = MuiColorWheelMath.nudge(hue: hue, saturation: saturation, dx: dx, dy: dy)
    hue = result.hue
    saturation = result.saturation
    onEnd()
  }
}
