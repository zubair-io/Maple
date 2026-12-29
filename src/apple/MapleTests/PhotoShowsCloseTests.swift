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

    /// The editor's header: the button by default, and what the host asks for without it.
    func testTheEditorsBackButtonShowsUnlessTheHostTurnsItOff() {
      let shown = width(of: header)
      let hidden = width(of: header.environment(\.photoShowsClose, false))
      XCTAssertGreaterThanOrEqual(shown - hidden, 44, "one round button narrower")
    }

    private var header: some View {
      FloatingImageHeader(identifierPrefix: "editor", onBack: {}) {
        Color.clear.frame(width: 80)
      } trailing: {
        Color.clear.frame(width: 44)
      }
      .fixedSize()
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
