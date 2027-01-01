// PhotoMenuRow.swift — one row of a photo's menu, for the standard grid's
// SwiftUI menu and the Rust grid's UIKit one.

import SwiftUI

#if os(iOS)
  import UIKit
#endif

struct PhotoMenuRow {
  let title: String
  let symbol: String
  var isDestructive = false
  let identifier: String
  /// Nil when the row only explains why the action isn't offered.
  let action: (() -> Void)?
}

#if os(iOS)
  extension PhotoMenuRow {
    @MainActor
    var menuAction: UIAction {
      let attributes: UIMenuElement.Attributes =
        action == nil ? .disabled : isDestructive ? .destructive : []
      let element = UIAction(
        title: title, image: action == nil ? nil : UIImage(systemName: symbol),
        attributes: attributes
      ) { _ in action?() }
      element.accessibilityIdentifier = identifier
      return element
    }
  }
#endif
