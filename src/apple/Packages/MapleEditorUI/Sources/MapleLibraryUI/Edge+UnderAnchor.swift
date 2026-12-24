import SwiftUI

extension Edge {
  /// The arrow edge of a popover that opens under its button: AppKit names
  /// the button's edge, UIKit the popover's own.
  static var underAnchor: Edge {
    #if os(macOS)
      .bottom
    #else
      .top
    #endif
  }
}
