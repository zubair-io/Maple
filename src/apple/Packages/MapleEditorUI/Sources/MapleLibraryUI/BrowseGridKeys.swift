#if os(iOS)
  import SwiftUI
  import UIKit

  /// Hears the hardware keyboard for the grid (#6968). iPadOS holds SwiftUI's
  /// focus back until an arrow or Tab is pressed, so `onKeyPress` misses the
  /// first P or 1. This view is first responder instead, and takes no text, so
  /// it never summons the software keyboard.
  struct BrowseGridKeys: UIViewRepresentable {
    struct Key {
      let input: String
      var modifiers: UIKeyModifierFlags = []
      let action: () -> Void
    }

    /// Empty while a name or a filter is being typed.
    let keys: [Key]
    let selectedID: AnyHashable?

    func makeUIView(context: Context) -> KeyView { KeyView() }

    func updateUIView(_ view: KeyView, context: Context) {
      let claims = view.keys.isEmpty || view.selectedID != selectedID
      view.keys = keys
      view.selectedID = selectedID
      if claims { view.claim() }
    }

    final class KeyView: UIView {
      var keys: [Key] = []
      var selectedID: AnyHashable?

      override var canBecomeFirstResponder: Bool { !keys.isEmpty }

      override var keyCommands: [UIKeyCommand]? {
        keys.map {
          let command = UIKeyCommand(
            input: $0.input, modifierFlags: $0.modifiers, action: #selector(press))
          command.wantsPriorityOverSystemBehavior = true
          return command
        }
      }

      override func didMoveToWindow() {
        super.didMoveToWindow()
        claim()
      }

      /// On the next turn, once a field that just closed has let go.
      func claim() {
        DispatchQueue.main.async { [weak self] in
          guard let self, window != nil, !keys.isEmpty, !isFirstResponder else { return }
          becomeFirstResponder()
        }
      }

      @objc private func press(_ command: UIKeyCommand) {
        keys.first { $0.input == command.input && $0.modifiers == command.modifierFlags }?.action()
      }
    }
  }
#endif
