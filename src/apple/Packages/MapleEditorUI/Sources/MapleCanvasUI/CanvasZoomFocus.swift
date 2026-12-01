import MapleRender
import SwiftUI

private struct CanvasZoomControllerKey: FocusedValueKey {
  typealias Value = CanvasZoomController
}

extension FocusedValues {
  /// The visible canvas's zoom controller, for menu commands.
  public var canvasZoomController: CanvasZoomController? {
    get { self[CanvasZoomControllerKey.self] }
    set { self[CanvasZoomControllerKey.self] = newValue }
  }
}
