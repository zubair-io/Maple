// EditorCropControls.swift — the crop toolbar bound to the edit (#638).
//
// Shown in the editor's control stack in place of the ruler while the Crop
// tool is armed. The toolbar itself is Maple UI's; this connects its
// presets, straighten angle, Reset and Done to the session, one undo step
// per action.

import MapleRender
import MapleUI
import SwiftUI

public struct EditorCropControls: View {
  @Bindable var state: EditorState
  @Environment(\.editorArrangement) private var arrangement

  public init(state: EditorState) {
    self.state = state
  }

  /// Straighten range in degrees (matches the reference renderer's ±45
  /// band).
  private static let straightenRange = -45.0...45.0

  @State private var straightenEditing = false

  public var body: some View {
    MuiCropToolbar(
      presets: CropAspect.presets.map { MuiCropToolbar.Preset(id: $0.id.rawValue, label: $0.label) },
      selectedPresetId: state.cropAspectId.rawValue,
      angle: straightenAngle,
      angleRange: Self.straightenRange,
      canReset: canReset,
      idPrefix: "editor-crop",
      background: arrangement == .rail ? .clear : MuiTokens.bg,
      usesLineSlider: arrangement == .rail,
      onSelectPreset: { id in
        if let aspect = CropAspectId(rawValue: id) { selectAspect(aspect) }
      },
      onStraightenEnded: {
        straightenEditing = false
        state.session.endEdit()
      },
      onReset: reset,
      // Exit crop — re-arm Exposure so the canvas renders the cropped
      // result. Matches the web `done()`.
      onDone: { state.arm(tool: .exposure) }
    )
  }

  /// Select an aspect-ratio preset. `.free` only unlocks; a fixed ratio
  /// snaps the crop to a centered rect of that ratio (preserving the
  /// angle). Mirrors the web `selectAspect`.
  private func selectAspect(_ id: CropAspectId) {
    state.setCropAspect(id)
    guard id != .free else { return }
    let native = state.session.nativeImageSize
    let imgW = native.width > 0 ? Double(native.width) : 1
    let imgH = native.height > 0 ? Double(native.height) : 1
    guard
      let ratio = CropAspect.resolveAspect(
        state.cropAspectPreset, imgW: imgW, imgH: imgH
      )
    else { return }
    state.commit(kind: .crop, description: "Crop aspect")
    let angle = state.session.model.crop.angle
    state.session.model.crop = CropGeometry.centeredCropForAspect(ratio, imgW, imgH, angle)
    state.session.endEdit()
  }

  private var straightenAngle: Binding<Double> {
    Binding(
      get: { state.session.model.crop.angle },
      set: { newValue in
        if !straightenEditing {
          straightenEditing = true
          // One transaction per drag (#2432): opened here, closed when
          // the toolbar reports the drag ended.
          state.commit(kind: .crop, description: "Straighten")
        }
        var crop = state.session.model.crop
        crop.angle = min(
          max(newValue, Self.straightenRange.lowerBound), Self.straightenRange.upperBound)
        state.session.model.crop = crop
      }
    )
  }

  private var canReset: Bool {
    !state.session.model.crop.isIdentity
  }

  private func reset() {
    guard canReset else { return }
    state.commit(kind: .crop, description: "Reset crop")
    state.session.model.crop = .identity
    state.setCropAspect(.free)
    state.session.endEdit()
  }
}
