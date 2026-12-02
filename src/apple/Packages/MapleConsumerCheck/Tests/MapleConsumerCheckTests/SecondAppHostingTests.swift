// Hosts each second-app screen once, headless: enough to prove the views can
// be built and laid out from public API. No RAW is opened; the editor points
// at a file that does not exist and shows its empty canvas.

import MapleConsumerCheck
import MapleLibrary
import MapleRender
import SwiftUI
import XCTest

#if canImport(AppKit)
  import AppKit
#elseif canImport(UIKit)
  import UIKit
#endif

@MainActor
final class SecondAppHostingTests: XCTestCase {
  private let size = CGSize(width: 1200, height: 800)

  func testAnotherAppCanHostTheFullEditor() {
    let missing = FileManager.default.temporaryDirectory
      .appendingPathComponent("maple-consumer-check-\(UUID().uuidString).dng")
    host(SecondAppEditor(fileURL: missing, onClose: {}) { _ in Text("Export") })
  }

  func testAnotherAppCanHostTheEditorViewWithItsOwnState() {
    let missing = FileManager.default.temporaryDirectory
      .appendingPathComponent("maple-consumer-check-\(UUID().uuidString).dng")
    host(SecondAppEditorScreen(session: EditSession(asset: AssetRef(url: missing)), onClose: {}))
  }

  func testAnotherAppCanHostTheLibrary() {
    host(SecondAppLibrary(onEdit: { _ in }))
  }

  func testAnotherAppCanFollowTheLocalFolderOnScreen() async throws {
    let folder = FileManager.default.temporaryDirectory
      .appendingPathComponent("maple-consumer-check-\(UUID().uuidString)", isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: folder) }
    let browse = BrowseViewModel()
    XCTAssertNil(browse.currentFolderURL)

    await browse.loadFolder(url: folder)
    XCTAssertEqual(browse.currentFolderURL, folder)

    browse.beginLoadingPhotosFilter()
    XCTAssertNil(browse.currentFolderURL)

    await browse.loadFolder(url: folder)
    browse.clear()
    XCTAssertNil(browse.currentFolderURL)
  }

  func testAFolderThatFailsToLoadIsNotTheFolderOnScreen() async {
    let missing = FileManager.default.temporaryDirectory
      .appendingPathComponent("maple-consumer-check-\(UUID().uuidString)", isDirectory: true)
    let browse = BrowseViewModel()

    await browse.loadFolder(url: missing)

    XCTAssertNotNil(browse.loadError)
    XCTAssertNil(browse.currentFolderURL)
  }

  private func host(_ view: some View, file: StaticString = #filePath, line: UInt = #line) {
    #if canImport(AppKit)
      let hosting = NSHostingView(rootView: view.frame(width: size.width, height: size.height))
      let window = NSWindow(
        contentRect: CGRect(origin: .zero, size: size), styleMask: [.borderless],
        backing: .buffered, defer: false)
      window.contentView = hosting
      window.orderBack(nil)
      // Long enough for `onAppear` and the first `task` to run, so the
      // editor builds its state and mounts the real screen.
      RunLoop.main.run(until: Date().addingTimeInterval(0.5))
      hosting.layoutSubtreeIfNeeded()
      XCTAssertEqual(hosting.fittingSize, size, file: file, line: line)
      window.orderOut(nil)
    #elseif canImport(UIKit)
      let controller = UIHostingController(rootView: view)
      controller.view.frame = CGRect(origin: .zero, size: size)
      let window = UIWindow(frame: CGRect(origin: .zero, size: size))
      window.rootViewController = controller
      window.isHidden = false
      RunLoop.main.run(until: Date().addingTimeInterval(0.5))
      controller.view.layoutIfNeeded()
      XCTAssertEqual(controller.view.bounds.size, size, file: file, line: line)
      window.isHidden = true
    #endif
  }
}
