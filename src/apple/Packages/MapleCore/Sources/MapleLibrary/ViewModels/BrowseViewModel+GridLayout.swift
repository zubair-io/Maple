import CoreGraphics
import Foundation

/// What a laid-out grid depends on, cheap to compare on every redraw.
struct BrowseGridLayoutKey: Equatable {
  let placement: BrowseArrangementMemoKey
  let folded: Set<String>
  let metrics: BrowseGridMetrics
}

/// The justified grid's positions, kept until the photos, their shapes, the
/// folds or the width change.
extension BrowseViewModel {
  /// The width the grid was last laid out at, so a grid that comes back is
  /// placed before it is measured again.
  public var lastGridWidth: CGFloat? { gridLayoutMemo?.key.metrics.width }

  public func gridLayout(
    _ visible: [AssetRef], sessions: [AssetRef.ID: EditSession], metrics: BrowseGridMetrics
  ) -> BrowseGridLayout {
    let key = BrowseGridLayoutKey(
      placement: memoKey(visible, sessions: sessions), folded: foldedSections, metrics: metrics)
    if let memo = gridLayoutMemo, memo.key == key { return memo.layout }
    let layout = BrowseGridLayout(
      sections: arrangedSections(visible, sessions: sessions), folded: foldedSections,
      metrics: metrics, aspectOf: { aspect(of: $0) })
    gridLayoutMemo = (key, layout)
    return layout
  }

  /// Selects the photo above or below the selected one, or the first photo
  /// when none is; false when there is no line that way.
  public func selectOnNextLine(forward: Bool, in visible: [AssetRef]) -> Bool {
    guard let layout = gridLayoutMemo?.layout else { return false }
    guard let id = selectedID else {
      selectNext(in: visible)
      return true
    }
    guard let next = layout.neighbour(of: id, forward: forward) else { return false }
    selectedID = next
    return true
  }
}
