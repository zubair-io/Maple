// EditorHslMixer.swift — the HSL tool's surface bound to the edit (#274).
//
// Replaces the group's living-slider stack while the HSL tool is armed,
// exactly as `EditorCropControls` does for Crop. HSL has no single primary
// field (24 sub-params, `ToolValueMapping.displayRange` is nil for it), so
// this IS its control surface. The panel itself is Maple UI's.
//
// The band list, the labels and the 24 key paths come from
// `HSLBand.all` / `HSLChannel` in MapleCore, which in turn take their
// band ORDER from raw-core's `HUE_CENTERS_DEG` — the same table the
// Oklab stage and the WGSL kernel use, so the chips can't drift from the
// pipeline's notion of which band is which.
//
// Every edit routes through `EditorState`'s sub-param value pipe
// (`arm(subParamId:)` + `setArmedDisplayValue`), the same path the ruler
// and wheel nudge use — so the value HUD, undo boundaries and the
// per-sub-param modified dots all follow a slider drag here.

import MapleRender
import MapleUI
import SwiftUI

public struct EditorHslMixer: View {
  @Bindable var state: EditorState

  public init(state: EditorState) {
    self.state = state
  }

  private static let bandsModeID = "bands"
  private static let curvesModeID = "curves"

  /// The band whose three sliders are shown. Derived from the armed
  /// sub-param so it survives an image switch through
  /// `ToolSubParamMemory` and stays in sync with the value HUD.
  private var selectedBand: HSLBand {
    let armed = state.armedSubParamId
    let match = HSLBand.all.first { band in
      HSLChannel.allCases.contains { channel in
        Tool.hslSubParamId(channel: channel, band: band) == armed
      }
    }
    return match ?? HSLBand.all[0]
  }

  private var isColorCurvesMode: Bool { state.colorCurvePicker.isColorCurvesMode }

  public var body: some View {
    MuiHslPanel(
      modes: modes,
      bands: isColorCurvesMode ? [] : bands,
      selectedBandId: selectedBand.id,
      idPrefix: "editor-hsl",
      onSelectMode: selectMode,
      onSelectBand: { id in
        if let band = HSLBand.all.first(where: { $0.id == id }) { select(band) }
      }
    ) {
      if isColorCurvesMode {
        ColorCurvesRibbonView(state: state)
      } else {
        VStack(spacing: 10) {
          ForEach(HSLChannel.allCases, id: \.self) { channel in
            channelSlider(channel, band: selectedBand)
          }
        }
      }
    }
  }

  // MARK: - Modes

  private var anyColorCurveModified: Bool {
    ColorCurveKind.allCases.contains { !state.session.model[keyPath: $0.keyPath].isIdentity }
  }

  private var modes: [MuiHslPanelMode] {
    [
      MuiHslPanelMode(
        id: Self.bandsModeID, label: "8-Band Mixer", isSelected: !isColorCurvesMode,
        isModified: HSLBand.all.contains(where: isModified), identifier: "editor-hsl-mode-bands"),
      MuiHslPanelMode(
        id: Self.curvesModeID, label: "Color Curves", isSelected: isColorCurvesMode,
        isModified: anyColorCurveModified, identifier: "editor-hsl-mode-curves"),
    ]
  }

  private func selectMode(_ id: String) {
    if id == Self.curvesModeID {
      if state.armedTool != .hsl { state.arm(tool: .hsl) }
      state.colorCurvePicker.isColorCurvesMode = true
    } else {
      state.colorCurvePicker.cancel()
      state.colorCurvePicker.isColorCurvesMode = false
    }
  }

  // MARK: - Bands

  private var bands: [MuiHslPanelBand] {
    HSLBand.all.map { band in
      MuiHslPanelBand(
        id: band.id, label: band.label,
        swatch: Color(
          red: Double((band.swatch >> 16) & 0xFF) / 255,
          green: Double((band.swatch >> 8) & 0xFF) / 255,
          blue: Double(band.swatch & 0xFF) / 255
        ),
        isModified: isModified(band))
    }
  }

  /// Arm the picked band, keeping the currently-armed channel so
  /// stepping across bands compares like with like.
  ///
  /// Arms the HSL tool first: `arm(subParamId:)` only accepts ids the
  /// ARMED tool declares, and this surface is also mounted un-armed in
  /// the stacked panel's Color group, where a band tap would otherwise
  /// be a dead click. `armedChannel` is read AFTER that arm so it sees
  /// the channel `ToolSubParamMemory` restored for HSL rather than the
  /// previous tool's unrelated sub-param.
  private func select(_ band: HSLBand) {
    if state.armedTool != .hsl { state.arm(tool: .hsl) }
    state.arm(subParamId: Tool.hslSubParamId(channel: armedChannel, band: band))
  }

  /// The channel the armed sub-param belongs to; Hue when nothing in
  /// this tool is armed yet.
  private var armedChannel: HSLChannel {
    let armed = state.armedSubParamId
    let match = HSLChannel.allCases.first { channel in
      HSLBand.all.contains { Tool.hslSubParamId(channel: channel, band: $0) == armed }
    }
    return match ?? .hue
  }

  /// True when any of the band's three fields is off its 0 default —
  /// drives the chip's modified dot.
  private func isModified(_ band: HSLBand) -> Bool {
    HSLChannel.allCases.contains { channel in
      abs(state.session.model[keyPath: channel.keyPath(for: band)]) > 1e-6
    }
  }

  // MARK: - Per-channel slider

  private func channelSlider(_ channel: HSLChannel, band: HSLBand) -> some View {
    let keyPath = channel.keyPath(for: band)
    let subParamId = Tool.hslSubParamId(channel: channel, band: band)
    return EditorSlider(
      label: channel.displayName,
      value: Binding(
        get: { state.session.model[keyPath: keyPath] },
        set: { newValue in
          // Arm before writing so the HUD, the undo burst and
          // `resetArmedTool` all target THIS (band, channel).
          if state.armedTool != .hsl { state.arm(tool: .hsl) }
          if state.armedSubParamId != subParamId {
            state.arm(subParamId: subParamId)
          }
          state.setArmedDisplayValue(newValue)
        }
      ),
      range: channel.range(for: band),
      isBipolar: true,
      defaultValue: 0,
      gradient: GradientCatalog.stops(for: .hsl, subParamId: subParamId),
      onEditingChanged: { editing in
        if editing {
          state.beginSliderInteraction(tool: .hsl, subParamID: subParamId)
        } else {
          state.endGesture()
        }
      }
    )
    .accessibilityIdentifier("editor-hsl-\(subParamId)")
  }
}
