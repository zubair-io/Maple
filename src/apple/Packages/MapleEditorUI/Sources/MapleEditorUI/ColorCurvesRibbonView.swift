// ColorCurvesRibbonView.swift — Oklab secondary color curves ribbon editor,
// 6-curve selector pills, quick-anchor hue dots, Lock Skin Tone action, and
// stage-input eyedropper overlay (#5077).

import MapleRender
import MapleTheme
import MapleUI
import SwiftUI

struct ColorCurvesRibbonView: View {
  @Bindable var state: EditorState
  @State private var draggedKnotIndex: Int?
  @State private var isDragging = false

  private var picker: ColorCurvePicker { state.colorCurvePicker }
  private var activeKind: ColorCurveKind { picker.activeKind }

  private var activeCurve: ToneCurve {
    state.session.model[keyPath: activeKind.keyPath]
  }

  var body: some View {
    VStack(alignment: .leading, spacing: 8) {
      curveSelectorPills
      ribbonCanvas
      bottomToolbar
    }
    .frame(maxWidth: .infinity, alignment: .leading)
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("editor-color-curves-view")
  }

  // MARK: - 6-Curve selector pills

  private var curveSelectorPills: some View {
    HStack(spacing: 4) {
      ForEach(ColorCurveKind.allCases) { kind in
        let isSelected = kind == activeKind
        let isModified = !state.session.model[keyPath: kind.keyPath].isIdentity
        Button {
          picker.activeKind = kind
        } label: {
          VStack(spacing: 3) {
            Text(kind.shortLabel)
              .font(.system(size: 10, weight: isSelected ? .semibold : .regular))
              .foregroundStyle(isSelected ? ProTokens.accent : ProTokens.textDim)
              .frame(maxWidth: .infinity)
              .padding(.vertical, 3)
              .background(
                RoundedRectangle(cornerRadius: MapleTokens.Radius.sm, style: .continuous)
                  .fill(isSelected ? ProTokens.accent(0x28) : Color.clear)
              )
              .overlay(
                RoundedRectangle(cornerRadius: MapleTokens.Radius.sm, style: .continuous)
                  .stroke(isSelected ? ProTokens.accent : Color.clear, lineWidth: 0.5)
              )
            Circle()
              .fill(isModified ? ProTokens.accent : Color.clear)
              .frame(width: 3, height: 3)
          }
          .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(kind.title)
        .accessibilityAddTraits(isSelected ? .isSelected : [])
        .accessibilityIdentifier("editor-color-curve-pill-\(kind.rawValue)")
      }
    }
  }

  // MARK: - Horizontal ribbon editor

  private var ribbonCanvas: some View {
    GeometryReader { geo in
      let size = geo.size
      let pts = activeCurve.points
      ZStack {
        RoundedRectangle(cornerRadius: MapleTokens.Radius.md, style: .continuous)
          .fill(ribbonGradient)
          .opacity(0.28)
        RoundedRectangle(cornerRadius: MapleTokens.Radius.md, style: .continuous)
          .stroke(ProTokens.border, lineWidth: 0.5)

        // Neutral midline (y = 0.5)
        Path { p in
          let midY = size.height * 0.5
          p.move(to: CGPoint(x: 0, y: midY))
          p.addLine(to: CGPoint(x: size.width, y: midY))
        }
        .stroke(ProTokens.textMuted.opacity(0.45), style: StrokeStyle(lineWidth: 1, dash: [4, 3]))

        // Evaluated spline curve
        Path { p in
          let steps = 96
          for i in 0...steps {
            let u = Double(i) / Double(steps)
            let val = activeKind.evaluate(at: u, points: pts)
            let pt = CGPoint(x: u * size.width, y: (1.0 - val) * size.height)
            if i == 0 { p.move(to: pt) } else { p.addLine(to: pt) }
          }
        }
        .stroke(ProTokens.accent, lineWidth: 2)

        // Knot handles
        ForEach(Array(pts.enumerated()), id: \.offset) { idx, knot in
          knotMarker(index: idx, knot: knot)
            .position(x: knot.x * size.width, y: (1.0 - knot.y) * size.height)
        }
      }
      .contentShape(Rectangle())
      .gesture(
        DragGesture(minimumDistance: 0)
          .onChanged { value in
            handleDrag(at: value.location, in: size)
          }
          .onEnded { _ in
            if isDragging {
              isDragging = false
              draggedKnotIndex = nil
              state.endGesture()
            }
          }
      )
    }
    .frame(height: 112)
    .accessibilityIdentifier("editor-color-curve-ribbon")
  }

  private func knotMarker(index: Int, knot: ToneCurvePoint) -> some View {
    Circle()
      .fill(ProTokens.bg)
      .frame(width: 12, height: 12)
      .overlay(Circle().stroke(ProTokens.accent, lineWidth: 2))
      .onTapGesture(count: 2) { removeKnot(at: index) }
      .focusable().focusEffectDisabled()
      .accessibilityElement()
      .accessibilityLabel("\(activeKind.title) knot \(index + 1)")
      .accessibilityValue(String(format: "Input %.0f%%, output %.0f%%", knot.x * 100, knot.y * 100))
      .accessibilityHint("Arrow keys move the knot. Delete removes it.")
      .accessibilityIdentifier("editor-color-curve-knot-\(index)")
      .accessibilityAdjustableAction { direction in
        nudgeKnot(at: index, dx: 0, dy: direction == .increment ? 0.01 : -0.01)
      }
      .accessibilityAction(named: Text("Move left")) { nudgeKnot(at: index, dx: -0.01, dy: 0) }
      .accessibilityAction(named: Text("Move right")) { nudgeKnot(at: index, dx: 0.01, dy: 0) }
      .accessibilityAction(named: Text("Delete knot")) { removeKnot(at: index) }
      .focusedValue(\.toneCurveKeyPress, { press in handleKnotKey(press, index: index) })
      .onKeyPress(keys: [.leftArrow, .rightArrow, .upArrow, .downArrow, .delete]) { press in
        handleKnotKey(press, index: index)
      }
  }

  private func handleKnotKey(_ press: KeyPress, index: Int) -> KeyPress.Result {
    guard press.modifiers.intersection([.command, .control, .option]).isEmpty else {
      return .ignored
    }
    guard press.phase != .up else { return .handled }
    if press.key == .delete {
      removeKnot(at: index)
    } else {
      let step = press.modifiers.contains(.shift) ? 0.05 : 0.01
      let dx = press.key == .leftArrow ? -step : press.key == .rightArrow ? step : 0
      let dy = press.key == .downArrow ? -step : press.key == .upArrow ? step : 0
      nudgeKnot(at: index, dx: dx, dy: dy)
    }
    return .handled
  }

  private func nudgeKnot(at index: Int, dx: Double, dy: Double) {
    let points = activeCurve.points
    guard points.indices.contains(index) else { return }
    let knot = points[index]
    let x = activeKind.clampX(knot.x + dx, in: points, index: index)
    let y = activeKind.clampY(forX: x, proposedY: knot.y + dy, in: points, excludingIndex: index)
    guard x != knot.x || y != knot.y else { return }
    let moved = points.enumerated().map { offset, point in offset == index ? (x: x, y: y) : point }
    state.commit(description: "Move \(activeKind.title) knot")
    state.session.model[keyPath: activeKind.keyPath] = ToneCurve(points: moved)
    state.session.endEdit()
  }

  private var ribbonGradient: LinearGradient {
    if activeKind.isPeriodic {
      return LinearGradient(
        colors: [
          Color(red: 0.77, green: 0.29, blue: 0.23),
          Color(red: 0.89, green: 0.82, blue: 0.29),
          Color(red: 0.25, green: 0.68, blue: 0.42),
          Color(red: 0.27, green: 0.71, blue: 0.77),
          Color(red: 0.23, green: 0.44, blue: 0.69),
          Color(red: 0.78, green: 0.31, blue: 0.69),
          Color(red: 0.77, green: 0.29, blue: 0.23),
        ],
        startPoint: .leading,
        endPoint: .trailing
      )
    } else if activeKind == .lumaVsSat {
      return LinearGradient(
        colors: [Color.black, Color(white: 0.45), Color.white],
        startPoint: .leading,
        endPoint: .trailing
      )
    } else {
      return LinearGradient(
        colors: [Color(white: 0.35), ProTokens.accent],
        startPoint: .leading,
        endPoint: .trailing
      )
    }
  }

  // MARK: - Bottom toolbar (quick anchors, Lock Skin Tone, Eyedropper, Reset)

  private var bottomToolbar: some View {
    HStack(spacing: 6) {
      if activeKind.isPeriodic {
        ForEach(Array(ColorCurveKind.quickHueAnchors.enumerated()), id: \.offset) { _, anchor in
          Button {
            insertQuickAnchor(deg: anchor.deg)
          } label: {
            Circle()
              .fill(swatchColor(anchor.swatch))
              .frame(width: 14, height: 14)
              .overlay(Circle().stroke(ProTokens.border, lineWidth: 0.5))
          }
          .buttonStyle(.plain)
          .accessibilityLabel("Anchor \(anchor.label)")
          .accessibilityIdentifier("editor-color-curve-anchor-\(anchor.id)")
        }

        Button {
          lockSkinTone()
        } label: {
          Text("Lock Skin")
            .font(.system(size: 10, weight: .medium))
            .foregroundStyle(ProTokens.text)
            .padding(.horizontal, 6)
            .padding(.vertical, 3)
            .background(
              RoundedRectangle(cornerRadius: MapleTokens.Radius.sm, style: .continuous)
                .fill(ProTokens.panel)
            )
            .overlay(
              RoundedRectangle(cornerRadius: MapleTokens.Radius.sm, style: .continuous)
                .stroke(ProTokens.border, lineWidth: 0.5)
            )
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Lock Skin Tone")
        .accessibilityIdentifier("editor-color-curve-lock-skin")
      }

      Spacer(minLength: 4)

      Button {
        if picker.isArmed { picker.cancel() } else { picker.arm() }
      } label: {
        MuiIcon(name: "colorize", size: .sm)
          .foregroundStyle(picker.isArmed ? ProTokens.accent : ProTokens.text)
          .padding(5)
          .background(
            RoundedRectangle(cornerRadius: MapleTokens.Radius.sm, style: .continuous)
              .fill(picker.isArmed ? ProTokens.accent(0x28) : ProTokens.panel)
          )
      }
      .buttonStyle(.plain)
      .disabled(!state.session.asset.isRaw)
      .accessibilityLabel("Sample color curve anchor from photo")
      .accessibilityAddTraits(picker.isArmed ? .isSelected : [])
      .accessibilityIdentifier("editor-color-curve-eyedropper")

      Button {
        resetActiveCurve()
      } label: {
        Text("Reset")
          .font(.system(size: 10, weight: .regular))
          .foregroundStyle(ProTokens.textMuted)
      }
      .buttonStyle(.plain)
      .disabled(activeCurve.isIdentity)
      .accessibilityLabel("Reset \(activeKind.title) curve")
      .accessibilityIdentifier("editor-color-curve-reset")
    }
  }

  // MARK: - Actions

  private func handleDrag(at location: CGPoint, in size: CGSize) {
    guard size.width > 1, size.height > 1 else { return }
    let u = min(max(Double(location.x / size.width), 0.0), 1.0)
    let rawY = min(max(1.0 - Double(location.y / size.height), 0.0), 1.0)
    var pts = activeCurve.points

    if !isDragging {
      isDragging = true
      state.commit(description: "Edit \(activeKind.title)")
      if let hit = pts.enumerated().min(by: {
        hypot(($0.element.x - u) * size.width, ($0.element.y - rawY) * size.height)
          < hypot(($1.element.x - u) * size.width, ($1.element.y - rawY) * size.height)
      }), hypot((hit.element.x - u) * size.width, (hit.element.y - rawY) * size.height) <= 18 {
        draggedKnotIndex = hit.offset
      } else {
        let clampedY = activeKind.clampY(forX: u, proposedY: rawY, in: pts)
        pts = activeKind.insertingAnchor(x: u, y: clampedY, into: ToneCurve(points: pts)).points
        let center = activeKind.isPeriodic ? u - floor(u) : u
        draggedKnotIndex = pts.firstIndex(where: { abs($0.x - center) < 1e-6 })
        if let index = draggedKnotIndex {
          let nextY = activeKind.clampY(
            forX: center, proposedY: clampedY, in: pts, excludingIndex: index)
          pts[index] = (x: center, y: nextY)
        }
        state.session.model[keyPath: activeKind.keyPath] = ToneCurve(points: pts)
        return
      }
    }

    guard let idx = draggedKnotIndex, pts.indices.contains(idx) else { return }
    let nextX = activeKind.clampX(u, in: pts, index: idx)
    let nextY = activeKind.clampY(forX: nextX, proposedY: rawY, in: pts, excludingIndex: idx)
    pts[idx] = (x: nextX, y: nextY)
    state.session.model[keyPath: activeKind.keyPath] = ToneCurve(points: pts)
  }

  private func removeKnot(at index: Int) {
    var pts = activeCurve.points
    guard pts.indices.contains(index) else { return }
    state.commit(description: "Remove \(activeKind.title) knot")
    pts.remove(at: index)
    state.session.model[keyPath: activeKind.keyPath] = ToneCurve(points: pts)
    state.session.endEdit()
  }

  private func insertQuickAnchor(deg: Double) {
    let next = activeKind.insertingAnchor(x: deg / 360.0, y: 0.5, into: activeCurve)
    guard next != activeCurve else { return }
    state.commit(description: "Anchor \(activeKind.title)")
    state.session.model[keyPath: activeKind.keyPath] = next
    state.session.endEdit()
  }

  private func lockSkinTone() {
    let next = activeKind.lockingSkinTone(into: activeCurve)
    guard next != activeCurve else { return }
    state.commit(description: "Lock Skin Tone")
    state.session.model[keyPath: activeKind.keyPath] = next
    state.session.endEdit()
  }

  private func resetActiveCurve() {
    guard !activeCurve.isIdentity else { return }
    state.commit(description: "Reset \(activeKind.title)")
    state.session.model[keyPath: activeKind.keyPath] = .identity
    state.session.endEdit()
  }

  private func swatchColor(_ hex: UInt32) -> Color {
    Color(
      red: Double((hex >> 16) & 0xFF) / 255,
      green: Double((hex >> 8) & 0xFF) / 255,
      blue: Double(hex & 0xFF) / 255
    )
  }
}

// MARK: - ColorCurvePickOverlay

public struct ColorCurvePickOverlay: View {
  let state: EditorState

  public init(state: EditorState) {
    self.state = state
  }
  @State private var sampleTask: Task<Void, Never>?
  private var picker: ColorCurvePicker { state.colorCurvePicker }

  public var body: some View {
    GeometryReader { geometry in
      let nativeSize = state.session.nativeImageSize
      let crop = state.session.model.crop
      Color.clear
        .contentShape(Rectangle())
        .onTapGesture { location in
          guard !state.session.isRendering, !picker.isSampling else { return }
          // Where the photo is drawn at the tap, mid-settle included.
          let shown = state.zoom.presentedGeometry(at: Date())
          // Crop only: raw-core's colour-curve sampler undoes the perspective
          // itself, so undoing it here would double it.
          let point = WhiteBalancePickGeometry.imagePoint(
            at: location, viewport: geometry.size, displayFrame: shown?.displayFrame ?? .zero,
            pan: shown?.panOffset ?? .zero, nativeSize: nativeSize, crop: crop)
          sampleTask = Task { await picker.pick(at: point) }
        }
        .accessibilityLabel("Color curve sampling canvas")
        .accessibilityIdentifier("editor-color-curve-pick-canvas")
        .overlay(alignment: .top) {
          HStack(spacing: 8) {
            Text(
              picker.message
                ?? (picker.isSampling
                  ? "Sampling colour…"
                  : "Tap the photo to place a \(picker.activeKind.title) anchor.")
            )
            .font(.caption)
            Button("Cancel") { picker.cancel() }
              .buttonStyle(.plain)
              .font(.caption.bold())
              .accessibilityIdentifier("editor-color-curve-pick-cancel")
          }
          .padding(.horizontal, 12)
          .padding(.vertical, 8)
          .background(.regularMaterial, in: Capsule())
          .padding(.top, 60)
        }
    }
    .onDisappear {
      sampleTask?.cancel()
      picker.cancel()
    }
  }
}
