#if os(macOS)
  import AppKit
  import MapleCore
  import MapleRender
  import SwiftUI
  import XCTest

  @testable import MapleEditorUI

  /// A host that draws the way back closes the editor with `EditorCloser` (#6872).
  @MainActor
  final class EditorCloserTests: XCTestCase {
    func testClosesAgainAfterTheEditorLeftAndCameBack() async throws {
      let closer = EditorCloser()
      let shell = Shell()
      let (window, editor) = show(shell, closer)
      await wait { closer.editor?.close != nil }
      XCTAssertTrue(closer())
      await wait { shell.closed.count == 1 }

      let exit = closer.editor
      window.contentView = nil
      await wait { closer.editor == nil }
      XCTAssertNil(exit?.close, "it still holds the photo that was left")
      XCTAssertFalse(closer(), "no editor is on screen")

      window.contentView = editor
      window.layoutIfNeeded()
      await wait { closer.editor?.close != nil }
      XCTAssertTrue(closer(), "the editor came back without its way out")
      await wait { shell.closed.count == 2 }
      XCTAssertEqual(shell.closed.count, 2)
      window.contentView = nil
    }

    func testAnEditorThatLeavesKeepsTheNextOnesWayOut() async throws {
      let closer = EditorCloser()
      let old = Shell()
      let new = Shell()
      let (oldWindow, _) = show(old, closer)
      await wait { closer.editor?.close != nil }
      let first = closer.editor
      let (newWindow, _) = show(new, closer)
      await wait { closer.editor !== first && closer.editor?.close != nil }

      oldWindow.contentView = nil
      try await Task.sleep(for: .milliseconds(300))
      XCTAssertTrue(closer())
      await wait { new.closed.count == 1 }
      XCTAssertEqual(new.closed.count, 1)
      XCTAssertEqual(old.closed, [])
      newWindow.contentView = nil
    }

    func testCallsTheHostsCurrentOnDismiss() async throws {
      let closer = EditorCloser()
      let shell = Shell()
      let (window, _) = show(shell, closer)
      await wait { closer.editor?.close != nil }
      shell.place = "after"
      try await Task.sleep(for: .milliseconds(300))
      XCTAssertTrue(closer())
      await wait { !shell.closed.isEmpty }
      XCTAssertEqual(shell.closed, ["after"])
      window.contentView = nil
    }

    /// Closing waits for the canvas's picture. Someone who leaves another way meanwhile, and
    /// opens an editor again, keeps that editor.
    func testALateCloseLeavesTheNextEditorOpen() async throws {
      let closer = EditorCloser()
      let shell = Shell()
      let (window, editor) = show(shell, closer)
      await wait { closer.editor?.close != nil }
      XCTAssertTrue(closer())
      window.contentView = nil
      window.contentView = editor
      window.layoutIfNeeded()
      try await Task.sleep(for: .seconds(3))
      XCTAssertEqual(shell.closed, [], "the first editor's close ended the one opened after it")

      await wait { closer.editor?.close != nil }
      XCTAssertTrue(closer())
      await wait { shell.closed.count == 1 }
      XCTAssertEqual(shell.closed.count, 1, "the editor opened after it no longer closes")
      window.contentView = nil
    }

    /// The same editor on to another photo, as from the filmstrip.
    func testALateCloseLeavesTheNextPhotoOpen() async throws {
      let closer = EditorCloser()
      let shell = Shell()
      let (window, _) = show(shell, closer)
      await wait { closer.editor?.close != nil }
      XCTAssertTrue(closer())
      shell.session = Shell.photo("b")
      try await Task.sleep(for: .seconds(3))
      XCTAssertEqual(shell.closed, [], "the first photo's close ended the next one's editor")

      XCTAssertTrue(closer())
      await wait { shell.closed.count == 1 }
      XCTAssertEqual(shell.closed.count, 1, "the next photo no longer closes")
      window.contentView = nil
    }

    @Observable @MainActor
    final class Shell {
      var place = "before"
      var session = photo("a")
      @ObservationIgnored var closed: [String] = []

      static func photo(_ name: String) -> EditSession {
        EditSession(asset: AssetRef(url: URL(fileURLWithPath: "/nonexistent/\(name).jpg")))
      }
    }

    private struct Pane: View {
      let shell: Shell
      let closer: EditorCloser

      var body: some View {
        let place = shell.place
        EditorSessionHost(session: shell.session, onDismiss: { shell.closed.append(place) })
          .environment(\.editorCloser, closer)
      }
    }

    private func show(_ shell: Shell, _ closer: EditorCloser) -> (NSWindow, NSView) {
      let window = NSWindow(
        contentRect: NSRect(x: 0, y: 0, width: 900, height: 600), styleMask: [],
        backing: .buffered, defer: false)
      window.isReleasedWhenClosed = false
      let editor = NSHostingView(rootView: Pane(shell: shell, closer: closer))
      window.contentView = editor
      window.layoutIfNeeded()
      return (window, editor)
    }

    private func wait(until isDone: () -> Bool) async {
      for _ in 0..<100 where !isDone() {
        try? await Task.sleep(for: .milliseconds(50))
      }
    }
  }
#endif
