#if os(iOS)
  import XCTest

  @testable import Maple

  @MainActor
  final class BackSwipeGateTests: XCTestCase {
    func testOnlyABackwardSwipeGoesBack() {
      XCTAssertTrue(
        BackSwipeGate.isBackward(CGPoint(x: 300, y: 40), isRightToLeft: false))
      XCTAssertTrue(
        BackSwipeGate.isBackward(.zero, isRightToLeft: false), "a flick may not report speed yet")
      XCTAssertFalse(
        BackSwipeGate.isBackward(CGPoint(x: 60, y: 300), isRightToLeft: false), "a scroll")
      XCTAssertFalse(BackSwipeGate.isBackward(CGPoint(x: -300, y: 0), isRightToLeft: false))
      XCTAssertTrue(BackSwipeGate.isBackward(CGPoint(x: -300, y: 0), isRightToLeft: true))
    }

    func testItAnswersOnlyWhileInstalledAndGivesTheSwipeBack() {
      let stack = UINavigationController(rootViewController: UIViewController())
      let swipe = UIPanGestureRecognizer()
      let original = Original()
      swipe.delegate = original
      let gate = BackSwipeGate(recognizer: swipe, stack: stack)
      XCTAssertTrue(swipe.delegate === gate)
      XCTAssertFalse(gate.gestureRecognizer(swipe, shouldReceive: UITouch()), "nothing to go to")
      stack.pushViewController(UIViewController(), animated: false)
      XCTAssertTrue(gate.gestureRecognizer(swipe, shouldReceive: UITouch()))
      XCTAssertTrue(
        gate.responds(
          to: #selector(
            UIGestureRecognizerDelegate.gestureRecognizer(
              _:shouldRecognizeSimultaneouslyWith:))),
        "UIKit still sorts the swipe out from scrolling")
      gate.restore()
      XCTAssertTrue(swipe.delegate === original)
    }

    private final class Original: NSObject, UIGestureRecognizerDelegate {
      func gestureRecognizer(
        _ gestureRecognizer: UIGestureRecognizer,
        shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer
      ) -> Bool { true }
    }
  }
#endif
