import MapleRender
import MapleUI
import SwiftUI

/// The armed tool's ruler: the same slider as the stacked panel, in a ruler
/// style, bound to the armed tool's field.
public struct EditorRuler: View {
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
