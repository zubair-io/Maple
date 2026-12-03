// A screen of the second app's own with no folder grid can carry Maple's
// browse header (#6389). Hosted once, headless, to prove it is built from
// public API and lays out.

import MapleConsumerCheck
import SwiftUI
import XCTest

#if canImport(AppKit)
  import AppKit
#elseif canImport(UIKit)
  import UIKit
#endif

@MainActor
final class SecondAppBrowseHeaderTests: XCTestCase {
  func testAnotherAppCanPutMaplesBrowseHeaderOverAScreenOfItsOwn() {
    let size = CGSize(width: 1200, height: 800)
    let screen = SecondAppMapScreen(
      isSidebarVisible: true, onSearch: {}, onSettings: {}, onToggleSidebar: {})
    #if canImport(AppKit)
      let hosting = NSHostingView(rootView: screen.frame(width: size.width, height: size.height))
      hosting.frame = CGRect(origin: .zero, size: size)
      hosting.layoutSubtreeIfNeeded()
      XCTAssertEqual(hosting.fittingSize, size)
    #elseif canImport(UIKit)
      let controller = UIHostingController(rootView: screen)
      controller.view.frame = CGRect(origin: .zero, size: size)
      controller.view.layoutIfNeeded()
      XCTAssertEqual(controller.view.bounds.size, size)
    #endif
  }
}
