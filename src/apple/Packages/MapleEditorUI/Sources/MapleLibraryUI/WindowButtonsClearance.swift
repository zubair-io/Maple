import SwiftUI

/// Starts a view that touches the window's top edge below the buttons an iPad
/// window draws in that corner. Full screen has none, so nothing moves there.
private struct WindowButtonsClearance: ViewModifier {
  let isOn: Bool
  @State private var height: CGFloat = 0

  func body(content: Content) -> some View {
    #if os(iOS)
      content
        .padding(.top, isOn ? height : 0)
        .onGeometryChange(for: CGFloat.self) {
          $0.containerCornerInsets.topLeading.height
        } action: {
          height = $0
        }
    #else
      content
    #endif
  }
}

extension View {
  package func clearsWindowButtons(_ isOn: Bool = true) -> some View {
    modifier(WindowButtonsClearance(isOn: isOn))
  }
}
