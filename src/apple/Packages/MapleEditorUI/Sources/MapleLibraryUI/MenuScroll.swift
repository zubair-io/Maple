import SwiftUI

extension View {
  /// A menu's rows, as tall as they need, scrolling where a keyboard or a
  /// phone held sideways leaves less room.
  func scrollsAsMenu(upTo maxHeight: CGFloat = .infinity) -> some View {
    modifier(MenuScroll(maxHeight: maxHeight))
  }
}

private struct MenuScroll: ViewModifier {
  let maxHeight: CGFloat
  @State private var contentHeight: CGFloat?

  func body(content: Content) -> some View {
    let height = min(contentHeight ?? maxHeight, maxHeight)
    ScrollView {
      content.onGeometryChange(for: CGFloat.self) {
        $0.size.height
      } action: {
        contentHeight = $0
      }
    }
    .scrollBounceBehavior(.basedOnSize)
    .frame(idealHeight: height.isFinite ? height : nil, maxHeight: height)
  }
}
