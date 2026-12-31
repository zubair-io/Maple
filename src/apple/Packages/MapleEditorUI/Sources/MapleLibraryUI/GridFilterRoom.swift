import SwiftUI

/// The rows above the photos, under the floating filter button (#6904). The
/// first row starts beside the button and is at least as tall as it, so a
/// folder's name shares its line; the rows below have the full width.
struct GridFilterRoom: Layout {
  /// What the button covers; zero while there is none.
  var button: CGSize = .zero

  func frames(of rows: [(CGFloat) -> CGSize], width: CGFloat) -> [CGRect] {
    var bottom: CGFloat = 0
    return rows.enumerated().map { index, size in
      let isBeside = index == 0
      let leading = isBeside ? button.width : 0
      let fitted = size(max(0, width - leading))
      let height = isBeside ? max(button.height, fitted.height) : fitted.height
      defer { bottom += height }
      return CGRect(
        x: leading, y: bottom + (height - fitted.height) / 2,
        width: fitted.width, height: fitted.height)
    }
  }

  func sizeThatFits(
    proposal: ProposedViewSize, subviews: Subviews, cache: inout ()
  ) -> CGSize {
    let width =
      proposal.width
      ?? subviews.enumerated().map { index, row in
        row.sizeThatFits(.unspecified).width + (index == 0 ? button.width : 0)
      }.max() ?? 0
    guard let last = frames(of: rows(subviews), width: width).last else {
      return CGSize(width: width, height: 0)
    }
    let height = subviews.count == 1 ? max(button.height, last.height) : last.maxY
    return CGSize(width: width, height: height)
  }

  func placeSubviews(
    in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()
  ) {
    for (row, frame) in zip(subviews, frames(of: rows(subviews), width: bounds.width)) {
      row.place(
        at: CGPoint(x: bounds.minX + frame.minX, y: bounds.minY + frame.minY),
        proposal: ProposedViewSize(width: bounds.width - frame.minX, height: nil))
    }
  }

  private func rows(_ subviews: Subviews) -> [(CGFloat) -> CGSize] {
    subviews.map { row in { row.sizeThatFits(ProposedViewSize(width: $0, height: nil)) } }
  }
}
