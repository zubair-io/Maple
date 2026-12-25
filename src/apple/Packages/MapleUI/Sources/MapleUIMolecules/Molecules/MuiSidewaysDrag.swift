// MuiSidewaysDrag.swift — the drag of a slider that sits in a scrolling panel.
//
// SwiftUI's `DragGesture` claims a touch that moves either way, so a swipe up
// the panel that starts on a slider would move the slider. On iOS this drag
// begins only for a mostly sideways movement and leaves the rest to the scroll.
// The hold is a UIKit recognizer too: SwiftUI's own stops the scroll as well.

import SwiftUI

extension View {
  /// `onChanged` receives the distance since the drag began. `onEnded` follows
  /// a drag or a hold, also when the system takes it away, so it can arrive
  /// twice for one touch.
  @ViewBuilder
  func sidewaysDrag(
    or fallback: some Gesture,
    onChanged: @escaping (CGFloat) -> Void,
    onHold: @escaping () -> Void,
    onEnded: @escaping () -> Void
  ) -> some View {
    #if os(iOS)
      if #available(iOS 18.0, *) {
        gesture(MuiSidewaysDrag(onChanged: onChanged, onEnded: onEnded))
          .gesture(MuiHold(onHold: onHold, onEnded: onEnded))
      } else {
        gesture(fallback)
      }
    #else
      gesture(fallback)
    #endif
  }
}

#if os(iOS)
  import UIKit

  @available(iOS 18.0, *)
  private struct MuiSidewaysDrag: UIGestureRecognizerRepresentable {
    let onChanged: (CGFloat) -> Void
    let onEnded: () -> Void

    func makeCoordinator(converter: CoordinateSpaceConverter) -> Coordinator { Coordinator() }

    func makeUIGestureRecognizer(context: Context) -> UIPanGestureRecognizer {
      let recognizer = UIPanGestureRecognizer()
      recognizer.maximumNumberOfTouches = 1
      recognizer.delegate = context.coordinator
      return recognizer
    }

    func handleUIGestureRecognizerAction(_ recognizer: UIPanGestureRecognizer, context: Context) {
      switch recognizer.state {
      case .began, .changed: onChanged(recognizer.translation(in: recognizer.view).x)
      case .ended, .cancelled, .failed: onEnded()
      default: break
      }
    }
  }

  @available(iOS 18.0, *)
  private struct MuiHold: UIGestureRecognizerRepresentable {
    let onHold: () -> Void
    let onEnded: () -> Void

    func makeCoordinator(converter: CoordinateSpaceConverter) -> Coordinator { Coordinator() }

    func makeUIGestureRecognizer(context: Context) -> UILongPressGestureRecognizer {
      let recognizer = UILongPressGestureRecognizer()
      recognizer.delegate = context.coordinator
      return recognizer
    }

    func handleUIGestureRecognizerAction(
      _ recognizer: UILongPressGestureRecognizer, context: Context
    ) {
      switch recognizer.state {
      case .began: onHold()
      case .ended, .cancelled, .failed: onEnded()
      default: break
      }
    }
  }

  private final class Coordinator: NSObject, UIGestureRecognizerDelegate {
    func gestureRecognizerShouldBegin(_ recognizer: UIGestureRecognizer) -> Bool {
      guard let pan = recognizer as? UIPanGestureRecognizer else { return true }
      let velocity = pan.velocity(in: pan.view)
      return abs(velocity.x) > abs(velocity.y)
    }

    func gestureRecognizer(
      _ recognizer: UIGestureRecognizer,
      shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer
    ) -> Bool {
      !(other.view is UIScrollView)
    }
  }
#endif
