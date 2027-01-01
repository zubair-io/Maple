#if os(macOS)
  import AppKit
  import MapleCanvasUI
  import SwiftUI
  import XCTest

  @testable import MapleLibraryUI

  /// The path line replaces Close on Preview and the editor (#6943).
  @MainActor
  final class PhotoPathLineTests: XCTestCase {
    private let folders = ["/Photos", "/Photos/2026", "/Photos/2026/Lisbon"]
      .map { URL(fileURLWithPath: $0) }

    func testAWideWindowShowsTheFoldersAboveAndANarrowOneStartsAtThePhotosOwn() {
      let path = path(folders)
      XCTAssertEqual(path.above(width: 760).map(\.lastPathComponent), ["Photos", "2026"])
      XCTAssertEqual(path.above(width: 759), [])
      XCTAssertEqual(path.ownFolder, "Lisbon")
    }

    func testASourceWithoutFoldersGoesByItsTitle() {
      let path = path([])
      XCTAssertEqual(path.ownFolder, "Photo Library")
      XCTAssertEqual(path.above(width: 1200), [])
    }

    /// The line takes Close's place, keeps its height clear for the controls
    /// and gives the photo the whole window.
    func testTheLineTurnsCloseOffAndKeepsTheFootClear() {
      let seen = Seen()
      let size = CGSize(width: 900, height: 600)
      let host = NSHostingView(
        rootView: Probe(seen: seen).photoPathLine(path(folders))
          .frame(width: size.width, height: size.height))
      host.frame = CGRect(origin: .zero, size: size)
      host.layoutSubtreeIfNeeded()
      XCTAssertEqual(seen.showsClose, false)
      XCTAssertEqual(seen.fillsWindow, true)
      XCTAssertEqual(seen.foot, 56)
    }

    /// Leaving while Undo or Redo is being saved would leave the photo and
    /// its edit file out of step.
    func testNothingOnTheLineCanBePressedWhileAnEditIsBeingSaved() throws {
      XCTAssertEqual(try pressesOfTheCamera(isBusy: false), 1)
      XCTAssertEqual(try pressesOfTheCamera(isBusy: true), 0)
    }

    private func pressesOfTheCamera(isBusy: Bool) throws -> Int {
      let presses = Presses()
      let path = PhotoPath(
        folders: folders, folderTitle: "", photo: "a.dng", onFolder: { _ in presses.count += 1 })
      let size = CGSize(width: 900, height: 600)
      let host = NSHostingView(
        rootView: Color.clear.photoPathLine(path, isBusy: isBusy)
          .frame(width: size.width, height: size.height))
      let window = NSWindow(
        contentRect: CGRect(origin: .zero, size: size), styleMask: .borderless, backing: .buffered,
        defer: false)
      window.isReleasedWhenClosed = false
      window.contentView = host
      window.orderFront(nil)
      defer { window.close() }
      host.layoutSubtreeIfNeeded()
      for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
        let event = try XCTUnwrap(
          NSEvent.mouseEvent(
            with: type, location: CGPoint(x: 38, y: 28), modifierFlags: [],
            timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
            context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
        window.sendEvent(event)
      }
      RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.1))
      return presses.count
    }

    private final class Presses {
      var count = 0
    }

    private func path(_ folders: [URL]) -> PhotoPath {
      PhotoPath(
        folders: folders, folderTitle: "Photo Library", photo: "a.dng", onFolder: { _ in })
    }

    @MainActor
    private final class Seen {
      var showsClose: Bool?
      var fillsWindow: Bool?
      var foot: CGFloat?
    }

    private struct Probe: View {
      let seen: Seen
      @Environment(\.photoShowsClose) private var showsClose
      @Environment(\.photoCanvasFillsWindow) private var fillsWindow

      var body: some View {
        GeometryReader { geometry in
          let _ = record(geometry.safeAreaInsets.bottom)
          Color.clear
        }
      }

      private func record(_ foot: CGFloat) {
        seen.showsClose = showsClose
        seen.fillsWindow = fillsWindow
        seen.foot = foot
      }
    }
  }
#endif
