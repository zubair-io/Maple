// SheetMinimumSize.swift — a sheet's minimum size on a Mac or iPad, and none
// on a phone (#6393).
//
// A minimum stops a Mac or iPad sheet from collapsing to its content. On a
// phone (compact width) the sheet already fills the screen, and a minimum
// wider than the screen cuts the title and the buttons off at both edges.

import SwiftUI

private struct SheetMinimumSize: ViewModifier {
  let width: CGFloat
  let height: CGFloat
  #if os(iOS)
    @Environment(\.horizontalSizeClass) private var horizontalSizeClass
  #endif

  private var isCompact: Bool {
    #if os(iOS)
      horizontalSizeClass == .compact
    #else
      false
    #endif
  }

  func body(content: Content) -> some View {
    content.frame(minWidth: isCompact ? nil : width, minHeight: isCompact ? nil : height)
  }
}

extension View {
  /// The sheet's minimum size at regular width; at compact width it takes
  /// the screen as it is.
  func sheetMinimumSize(width: CGFloat, height: CGFloat) -> some View {
    modifier(SheetMinimumSize(width: width, height: height))
  }
}
