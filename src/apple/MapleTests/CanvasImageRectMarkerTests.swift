import SwiftUI
import XCTest

@testable import MapleCanvasUI

#if os(iOS)
  @MainActor
  final class CanvasImageRectMarkerTests: XCTestCase {
    func testTheTextIsWrittenOnlyWhenTheRectChanges() {
      let writes = Counter()
      let host = UIHostingController(rootView: canvas(step: 0, pan: .zero, writes: writes))
      let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 300, height: 300))
      window.rootViewController = host
      window.isHidden = false
      redraw(host)
      let first = writes.count
      XCTAssertGreaterThan(first, 0)

      for step in 1...20 {
        host.rootView = canvas(step: step, pan: .zero, writes: writes)
        redraw(host)
      }
      XCTAssertEqual(writes.count, first, "A slider step wrote the photo's rect again")

      host.rootView = canvas(step: 20, pan: CGSize(width: 12, height: 0), writes: writes)
      redraw(host)
      XCTAssertGreaterThan(writes.count, first, "A pan must update the photo's rect")
    }

    private func redraw(_ host: UIViewController) {
      host.view.setNeedsLayout()
      host.view.layoutIfNeeded()
      RunLoop.main.run(until: Date().addingTimeInterval(0.03))
    }

    private func canvas(step: Int, pan: CGSize, writes: Counter) -> some View {
      ZStack {
        Text(verbatim: "\(step)")
        CanvasImageRectMarker(
          containerSize: CGSize(width: 300, height: 300),
          imageSize: CGSize(width: 300, height: 200), panOffset: pan,
          describe: { _, _, _ in
            writes.count += 1
            return ""
          }
        )
      }
    }

    private final class Counter { var count = 0 }
  }
#endif
