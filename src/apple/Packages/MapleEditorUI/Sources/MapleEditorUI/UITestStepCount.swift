#if DEBUG
  import SwiftUI

  /// Lets a UI test, which sees a control only after a gesture ends, count the
  /// values the gesture passed through. Off unless `MAPLE_UITEST_STEPS=1`.
  struct UITestStepCount: ViewModifier {
    let value: Double
    @State private var steps = 0

    private static let isOn = ProcessInfo.processInfo.environment["MAPLE_UITEST_STEPS"] == "1"

    func body(content: Content) -> some View {
      if Self.isOn {
        content
          .onChange(of: value) { steps += 1 }
          .overlay(alignment: .topLeading) {
            Color.clear.frame(width: 1, height: 1)
              .accessibilityElement()
              .accessibilityLabel("Value steps")
              .accessibilityValue(String(steps))
              .accessibilityIdentifier("uitest-steps")
          }
      } else {
        content
      }
    }
  }
#endif
