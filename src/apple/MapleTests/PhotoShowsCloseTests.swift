#if os(macOS)
  import AppKit
  import MapleCanvasUI
  import SwiftUI
  import XCTest

  @testable import MapleLibraryUI

  /// A host with its own way back leaves Preview's Close button out (#6872).
  @MainActor
  final class PhotoShowsCloseTests: XCTestCase {
    func testCloseShowsUnlessTheHostTurnsItOff() {
      let shown = width(of: controls)
      let hidden = width(of: controls.environment(\.photoShowsClose, false))
      XCTAssertGreaterThanOrEqual(shown - hidden, 48, "one round button narrower")
    }

    /// Info stays, so what changes is Close alone.
    private var controls: some View {
      PreviewTopControls(
        hasClip: false, playsMotionClip: .constant(false), isInfoOpen: false, onClose: {},
        onToggleInfo: {}
      )
      .environment(\.previewShowsInfoButton, true)
      .fixedSize()
    }

    private func width(of view: some View) -> CGFloat {
      NSHostingView(rootView: view).fittingSize.width
    }
  }
#endif
