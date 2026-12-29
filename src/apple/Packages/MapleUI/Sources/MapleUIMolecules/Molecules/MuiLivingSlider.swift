// MuiLivingSlider.swift — Maple UI Molecules-L1 (unified-component-catalog.md
// §2.1). The gradient-track slider, its two ruler styles and Transit's two
// looks, which `MuiLivingSliderTransit.swift` draws.

import SwiftUI

/// A moment of a slider's movement that a host may want to make felt.
public enum MuiSliderFeedback: Equatable, Sendable {
  /// Crossing the default: the zero notch of a two-sided slider.
  case notch
  /// Reaching either end of the range.
  case limit
  /// A reset, or the switch to fine adjustment.
  case selection
}

/// One relative slider contract: a transaction per drag or held key, canonical
/// reset, 0.25× fine drag and accessible value keys (#3250).
public struct MuiLivingSlider: View {
  public enum Style: Sendable {
    case living
    case dragBar
    case verticalDragBar
    /// Transit's slider: a hairline filled from the default to the value.
    case line
    /// Transit's phone ruler: a long scale that moves under a fixed needle.
    case tape
  }

  /// The colours a host's theme may replace.
  public struct Palette: Sendable {
    let track: Color
    let trackHi: Color
    let label: Color
    let value: Color

    public init(track: Color, trackHi: Color, label: Color, value: Color) {
      self.track = track
      self.trackHi = trackHi
      self.label = label
      self.value = value
    }

    public static let tokens = Palette(
      track: MuiTokens.border, trackHi: MuiTokens.borderHi, label: MuiTokens.textMuted,
      value: MuiTokens.textMuted)
  }

  let label: String
  @Binding public var value: Double
  let range: ClosedRange<Double>
  let isBipolar: Bool
  let defaultValue: Double
  let gradientStops: [Gradient.Stop]?
  let displayValue: String?
  let style: Style
  let palette: Palette
  let onFeedback: (MuiSliderFeedback) -> Void
  public let onEditingChanged: ((Bool) -> Void)?
  let onCommit: (() -> Void)?

  @Environment(\.isEnabled) private var isEnabled
  @FocusState private var focused: Bool
  @GestureState private var dragging = false
  @State private var dragStart: Double?
  @State private var dragStartTranslation: CGFloat = 0
  @State private var lastTranslation: CGFloat = 0
  @State private var interacting = false
  @State private var fineMode = false
  @State private var lastDragEnd = Date.distantPast

  static let tickCount = 21
  static let centerTickIndex = 10
  /// How far a finger may shake during a tap without moving the value.
  private static let tapReach: CGFloat = 4

  public init(
    label: String, value: Binding<Double>, range: ClosedRange<Double>,
    isBipolar: Bool = false, defaultValue: Double = 0,
    gradient: [Gradient.Stop]? = nil, displayValue: String? = nil,
    style: Style = .living, palette: Palette = .tokens,
    onFeedback: @escaping (MuiSliderFeedback) -> Void = { _ in },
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
    self.palette = palette
    self.onFeedback = onFeedback
    self.onEditingChanged = onEditingChanged
    self.onCommit = onCommit
  }

  /// Evenly spaced stops, for a host that has only a list of colours.
  public static func evenStops(_ colors: [Color]) -> [Gradient.Stop] {
    colors.enumerated().map { index, color in
      Gradient.Stop(color: color, location: Double(index) / Double(max(colors.count - 1, 1)))
    }
  }

  /// A signed readout with a unit, for a host whose value has one.
  public static func readout(value: Double, step: Double, unit: String) -> String {
    MuiScrubMath.formatSignedValue(value, step: step, unit: unit)
  }

  /// The readout a slider over `range` shows, for a host that draws it elsewhere.
  public static func readout(value: Double, range: ClosedRange<Double>) -> String {
    MuiLivingSliderMath.format(value: value, range: range)
  }

  private var formattedValue: String {
    displayValue ?? Self.readout(value: value, range: range)
  }

  private var isModified: Bool {
    MuiLivingSliderMath.isModified(value: value, defaultValue: defaultValue, range: range)
  }

  private var isRuler: Bool { style != .living }

  private var trackHeight: CGFloat? {
    switch style {
    case .living: 28
    case .dragBar: 30
    case .verticalDragBar: nil
    case .line: 18
    case .tape: 40
    }
  }

  private var gradient: LinearGradient {
    let stops =
      gradientStops ?? [
        Gradient.Stop(color: palette.track, location: 0),
        Gradient.Stop(color: palette.trackHi, location: 1),
      ]
    return style == .verticalDragBar
      ? LinearGradient(stops: stops, startPoint: .bottom, endPoint: .top)
      : LinearGradient(stops: stops, startPoint: .leading, endPoint: .trailing)
  }

  public var body: some View {
    VStack(spacing: 4) {
      if style == .living {
        HStack {
          Text(label).font(MuiTokens.TypeScale.font(.toolLabel)).foregroundStyle(palette.label)
          Spacer()
          Text(formattedValue).font(MuiTokens.TypeScale.font(.valueChip)).monospacedDigit()
            .foregroundStyle(isModified ? MuiTokens.primary : palette.value)
        }
        .accessibilityHidden(true)
      }
      if style == .line {
        MuiSliderLineReadout(label: label, value: formattedValue, isModified: isModified)
      }
      GeometryReader { geometry in
        let width = geometry.size.width
        let pct = MuiLivingSliderMath.pctUnipolar(value: value, range: range)
        let defaultPct = MuiLivingSliderMath.pctUnipolar(value: defaultValue, range: range)
        switch style {
        case .living:
          ZStack(alignment: .leading) {
            Capsule().fill(gradient).frame(height: 8)
              .overlay(Capsule().strokeBorder(palette.trackHi, lineWidth: 0.5))
            if isBipolar {
              Rectangle().fill(.white.opacity(0.8)).frame(width: 1.5, height: 8)
                .position(x: width / 2, y: 8)
            }
            Circle().fill(.white).frame(width: 16, height: 16)
              .shadow(color: .black.opacity(0.45), radius: 1, y: 0.5)
              .overlay(
                Circle().strokeBorder(
                  focused || isModified ? MuiTokens.primary : .clear, lineWidth: 2)
              )
              .position(x: 8 + pct * max(width - 16, 0), y: 8)
          }
          .frame(height: 16).frame(maxHeight: .infinity).contentShape(Rectangle())
          .gesture(drag(travelLength: max(width - 16, 1)))
          .simultaneousGesture(TapGesture(count: 2).onEnded(doubleTapped))
          .simultaneousGesture(
            LongPressGesture(minimumDuration: 0.5).onEnded { _ in enableFineMode() })

        case .dragBar:
          ZStack(alignment: .leading) {
            if let gradientStops, !gradientStops.isEmpty {
              Capsule().fill(gradient).frame(height: 8)
                .overlay(Capsule().strokeBorder(palette.trackHi.opacity(0.5), lineWidth: 0.5))
                .frame(maxHeight: .infinity, alignment: .center)
            } else {
              Rectangle()
                .fill(palette.track)
                .frame(height: 1)
                .frame(maxHeight: .infinity, alignment: .center)
            }

            ForEach(0..<Self.tickCount, id: \.self) { i in
              let x = width * CGFloat(i) / CGFloat(Self.tickCount - 1)
              let emphasized = i == Self.centerTickIndex
              Rectangle()
                .fill(emphasized ? palette.trackHi : palette.track)
                .frame(width: 1, height: emphasized ? 14 : 6)
                .position(x: x, y: 15)
            }

            Rectangle()
              .fill(MuiTokens.primary)
              .frame(width: 2, height: 22)
              .position(x: width * pct, y: 15)
          }
          .frame(height: 30).frame(maxHeight: .infinity).contentShape(Rectangle())
          .gesture(drag(travelLength: max(width, 1)))
          .simultaneousGesture(TapGesture(count: 2).onEnded(doubleTapped))
          .simultaneousGesture(
            LongPressGesture(minimumDuration: 0.5).onEnded { _ in enableFineMode() })

        case .verticalDragBar:
          let height = geometry.size.height
          let centerX = geometry.size.width / 2
          ZStack(alignment: .top) {
            if let gradientStops, !gradientStops.isEmpty {
              Capsule().fill(gradient).frame(width: 8)
                .overlay(Capsule().strokeBorder(palette.trackHi.opacity(0.5), lineWidth: 0.5))
                .frame(maxWidth: .infinity, alignment: .center)
            } else {
              Rectangle()
                .fill(palette.track)
                .frame(width: 1)
                .frame(maxWidth: .infinity, alignment: .center)
            }

            ForEach(0..<Self.tickCount, id: \.self) { i in
              let y = height * (1 - CGFloat(i) / CGFloat(Self.tickCount - 1))
              let emphasized = i == Self.centerTickIndex
              Rectangle()
                .fill(emphasized ? palette.trackHi : palette.track)
                .frame(width: emphasized ? 14 : 6, height: 1)
                .position(x: centerX, y: y)
            }

            Rectangle()
              .fill(MuiTokens.primary)
              .frame(width: 22, height: 2)
              .position(x: centerX, y: height * (1 - pct))
          }
          .frame(maxWidth: .infinity).contentShape(Rectangle())
          .gesture(drag(travelLength: max(height, 1), axis: .up))
          .simultaneousGesture(TapGesture(count: 2).onEnded(doubleTapped))
          .simultaneousGesture(
            LongPressGesture(minimumDuration: 0.5).onEnded { _ in enableFineMode() })

        case .line:
          MuiSliderLine(pct: pct, defaultPct: defaultPct, isFocused: focused)
            .padding(.vertical, 12)
            .contentShape(Rectangle())
            .sidewaysDrag(
              or: drag(travelLength: max(width - MuiSliderLine.thumb, 1))
                .simultaneously(
                  with: LongPressGesture(minimumDuration: 0.5).onEnded { _ in enableFineMode() }),
              onChanged: { move(by: $0, travelLength: max(width - MuiSliderLine.thumb, 1)) },
              onHold: enableFineMode,
              onEnded: finish
            )
            .simultaneousGesture(TapGesture(count: 2).onEnded(doubleTapped))
            .padding(.vertical, -12)

        case .tape:
          MuiSliderTape(pct: pct, defaultPct: defaultPct, isFine: fineMode)
            .contentShape(Rectangle())
            .gesture(drag(travelLength: max(width * MuiSliderTape.widths, 1), axis: .left))
            .simultaneousGesture(TapGesture(count: 2).onEnded(doubleTapped))
            .simultaneousGesture(
              LongPressGesture(minimumDuration: 0.5).onEnded { _ in enableFineMode() })
        }
      }
      .frame(height: trackHeight)
      .accessibilityHidden(true)
    }
    .padding(.horizontal, isRuler ? 0 : 16)
    .padding(.vertical, isRuler ? 0 : 6)
    .frame(minHeight: 44)
    .contentShape(Rectangle())
    .focusable(isEnabled).focused($focused).focusEffectDisabled()
    .accessibilityElement(children: .ignore)
    .accessibilityLabel(label).accessibilityValue(formattedValue)
    .accessibilityHint(
      "Arrow keys adjust. Double-tap resets. Hold for fine adjustment."
    )
    .accessibilityAdjustableAction { direction in
      guard isEnabled else { return }
      let delta = direction == .increment ? 1.0 : -1.0
      update(value + delta * MuiLivingSliderMath.keyboardStep(range: range))
      finish()
    }
    .accessibilityAction(named: "Reset") { reset() }
    .accessibilityAction(named: "Fine adjustment") { enableFineMode() }
    .onKeyPress(
      keys: [.leftArrow, .rightArrow, .upArrow, .downArrow, .home, .end],
      phases: [.down, .repeat, .up]
    ) { press in
      guard isEnabled, press.modifiers.intersection([.command, .control, .option]).isEmpty else {
        return .ignored
      }
      if press.phase == .up {
        finish()
        return .handled
      }
      let next: Double
      switch press.key {
      case .home: next = range.lowerBound
      case .end: next = range.upperBound
      default:
        let direction = press.key == .leftArrow || press.key == .downArrow ? -1.0 : 1.0
        next = value + direction * MuiLivingSliderMath.keyboardStep(range: range)
      }
      update(next)
      return .handled
    }
    .onChange(of: focused) { _, hasFocus in if !hasFocus { finish() } }
    .onChange(of: dragging) { _, active in if !active { finish() } }
    .onDisappear { finish() }
  }

  /// The way a finger moves to raise the value.
  private enum DragAxis { case right, left, up }

  /// The double-tap must run alongside this, not above it: a high-priority tap
  /// holds the drag back until the finger has moved about 50 points.
  private func drag(travelLength: CGFloat, axis: DragAxis = .right) -> some Gesture {
    let follow = { (gesture: DragGesture.Value) in
      let travel =
        switch axis {
        case .right: gesture.translation.width
        case .left: -gesture.translation.width
        case .up: -gesture.translation.height
        }
      if dragStart == nil {
        if isEnabled { focused = true }
        guard abs(travel) >= Self.tapReach else { return }
        dragStartTranslation = travel < 0 ? -Self.tapReach : Self.tapReach
      }
      move(by: travel, travelLength: travelLength)
    }
    return DragGesture(minimumDistance: 0)
      .updating($dragging) { _, active, _ in active = true }
      .onChanged(follow)
      .onEnded { gesture in
        follow(gesture)
        finish()
      }
  }

  private func move(by translation: CGFloat, travelLength: CGFloat) {
    guard isEnabled else { return }
    focused = true
    if dragStart == nil { dragStart = value }
    lastTranslation = translation
    let delta =
      (translation - dragStartTranslation) / travelLength * (range.upperBound - range.lowerBound)
    update((dragStart ?? value) + delta * (fineMode ? 0.25 : 1))
  }

  private func update(_ proposed: Double) {
    let next = min(max(proposed, range.lowerBound), range.upperBound)
    guard next != value else { return }
    if !interacting {
      onEditingChanged?(true)
      interacting = true
    }
    if let feedback = MuiLivingSliderMath.feedback(
      from: value, to: next, range: range, defaultValue: defaultValue)
    {
      onFeedback(feedback)
    }
    value = next
  }

  private func finish() {
    if interacting {
      onEditingChanged?(false)
      onCommit?()
    }
    interacting = false
    if dragStart != nil { lastDragEnd = Date() }
    dragStart = nil
    dragStartTranslation = 0
    lastTranslation = 0
    fineMode = false
  }

  private func enableFineMode() {
    guard isEnabled, !fineMode else { return }
    // The long press permits a little movement before it recognizes.
    // Anchor at that already-displayed value so sensitivity changes
    // affect only subsequent movement, without snapping backward.
    if dragStart != nil {
      dragStart = value
      dragStartTranslation = lastTranslation
    }
    fineMode = true
    onFeedback(.selection)
  }

  /// Two quick drags also pass for a double tap; they must not undo themselves.
  private func doubleTapped() {
    guard dragStart == nil, Date().timeIntervalSince(lastDragEnd) > 0.4 else { return }
    reset()
  }

  private func reset() {
    guard isEnabled else { return }
    finish()
    update(defaultValue)
    finish()
    // A reset is felt once, as a selection, whether or not the value had
    // to move: this replaces the notch or limit its own update asked for.
    onFeedback(.selection)
  }
}
