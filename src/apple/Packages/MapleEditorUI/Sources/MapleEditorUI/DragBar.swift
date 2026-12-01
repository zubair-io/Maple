import MapleRender
import MapleUI
import SwiftUI

/// Compatibility composition for the legacy layouts retired by #3252.
/// Every input is implemented by the same LivingSlider as the stacked panel.
public struct DragBar: View {
  @Bindable var state: EditorState
  public var style: MuiLivingSlider.Style = .dragBar

  public init(state: EditorState, style: MuiLivingSlider.Style = .dragBar) {
    self.state = state
    self.style = style
  }

  public var body: some View {
    LivingSliderRow(state: state, tool: state.armedTool, style: style)
      .disabled(!state.armedToolAcceptsValueEdits)
      .accessibilityIdentifier("editor-drag-bar")
  }
}
