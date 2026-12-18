// CanvasZoomController+PanArea.swift — the pan area a host names apart from
// the fit area (#6616; `CanvasZoomContext.panInsets`).

import CoreGraphics

extension CanvasZoomController {
  /// The pan area changed. The photo keeps its place unless that leaves it
  /// outside the new resting range. Returns whether a photo already on
  /// screen moved.
  @discardableResult
  public func panInsetsChanged(_ panInsets: CanvasViewportInsets?) -> Bool {
    guard panInsets != viewportPanInsets else { return false }
    viewportPanInsets = panInsets
    guard viewportPoints != .zero else { return false }
    let before = model
    carryIntoCurrentGeometry()
    guard model != before else { return false }
    commitToSession()
    return isChromeMeasured
  }
}
