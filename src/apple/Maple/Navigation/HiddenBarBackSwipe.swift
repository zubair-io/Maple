#if os(iOS)

  import SwiftUI
  import UIKit

  /// Keeps the system's interactive back swipe on a pushed screen that hides
  /// the navigation bar: UIKit refuses to start it while the bar is hidden.
  private struct HiddenBarBackSwipe: UIViewControllerRepresentable {
    func makeUIViewController(context: Context) -> BackSwipeController { BackSwipeController() }
    func updateUIViewController(_ controller: BackSwipeController, context: Context) {}
  }

  private final class BackSwipeController: UIViewController {
    private var gates: [BackSwipeGate] = []

    override func viewDidAppear(_ animated: Bool) {
      super.viewDidAppear(animated)
      guard gates.isEmpty, let stack = navigationController else { return }
      gates = Self.recognizers(of: stack).map { BackSwipeGate(recognizer: $0, stack: stack) }
    }

    override func viewWillDisappear(_ animated: Bool) {
      super.viewWillDisappear(animated)
      for gate in gates { gate.restore() }
      gates = []
    }

    private static func recognizers(of stack: UINavigationController) -> [UIGestureRecognizer] {
      let edge = [stack.interactivePopGestureRecognizer].compactMap { $0 }
      guard #available(iOS 26.0, *) else { return edge }
      return edge + [stack.interactiveContentPopGestureRecognizer].compactMap { $0 }
    }
  }

  /// Answers whether the swipe may start; the other public questions still go
  /// to UIKit's own delegate, which sorts the swipe out from scrolling. Its
  /// private ones don't: they are where it refuses a hidden bar.
  final class BackSwipeGate: NSObject, UIGestureRecognizerDelegate {
    private let recognizer: UIGestureRecognizer
    private weak var original: (any UIGestureRecognizerDelegate)?
    private weak var stack: UINavigationController?

    init(recognizer: UIGestureRecognizer, stack: UINavigationController) {
      self.recognizer = recognizer
      self.original = recognizer.delegate
      self.stack = stack
      super.init()
      recognizer.delegate = self
    }

    func restore() {
      guard recognizer.delegate === self else { return }
      recognizer.delegate = original
    }

    private var canPop: Bool {
      guard let stack else { return false }
      return stack.viewControllers.count > 1 && stack.transitionCoordinator == nil
    }

    func gestureRecognizer(
      _ gestureRecognizer: UIGestureRecognizer, shouldReceive touch: UITouch
    ) -> Bool { canPop }

    func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
      guard canPop, let stack else { return false }
      guard let pan = gestureRecognizer as? UIPanGestureRecognizer else { return true }
      let isRightToLeft = stack.view.effectiveUserInterfaceLayoutDirection == .rightToLeft
      return Self.isBackward(pan.velocity(in: stack.view), isRightToLeft: isRightToLeft)
    }

    /// A quick flick still reports no speed when it is asked about.
    static func isBackward(_ velocity: CGPoint, isRightToLeft: Bool) -> Bool {
      (isRightToLeft ? -velocity.x : velocity.x) >= abs(velocity.y)
    }

    override func responds(to selector: Selector!) -> Bool {
      super.responds(to: selector)
        || (Self.isPublic(selector) && original?.responds(to: selector) == true)
    }

    private static func isPublic(_ selector: Selector) -> Bool {
      !NSStringFromSelector(selector).hasPrefix("_")
    }

    override func forwardingTarget(for selector: Selector!) -> Any? { original }
  }

  extension View {
    /// For a pushed screen with the navigation bar hidden.
    func keepsBackSwipe() -> some View {
      background { HiddenBarBackSwipe().accessibilityHidden(true) }
    }
  }

#endif
