// EditorAutoResetReachabilityTests.swift — #2244.
//
// RESET shipped under epic #1370 and its `EditorState` method stayed correct
// and fully tested throughout. What broke once was reachability: PR #1388 put
// the buttons in `EditorHeader.swift`, the canvas-first redesign (#1534 /
// #1555) superseded that view with `PillHeader.swift`, and commit e9454f62a
// deleted it — taking the only entry points with it. Every state-layer test
// kept passing because they all call the methods directly.
//
// So this one asserts the wiring instead of the behaviour: some editor view,
// in the app target or in the MapleEditorUI package, must invoke
// `resetToFactoryDefaults()`. Source-scanning is deliberate: those SwiftUI
// views are not importable from this package's test bundle, and a real click test needs the XCUITest harness, which is
// fixture-gated and does not run in every `swift test`. This runs everywhere
// and fails the moment the last caller disappears again.
//
// AUTO is mounted in the shared PillHeader again (#3249). The phone header
// scrolls its trailing controls, keeping this action reachable at compact width.

import XCTest

final class EditorAutoResetReachabilityTests: XCTestCase {

  func testSharedEditorHeaderMountsAccessibleAutoControl() throws {
    let sources = try viewSources()
    let header = try XCTUnwrap(sources.first { $0.name == "PillHeader.swift" })
    let auto = try XCTUnwrap(sources.first { $0.name == "EditorAutoButton.swift" })
    XCTAssertTrue(header.text.contains("EditorAutoButton(state: state)"))
    XCTAssertTrue(auto.text.contains("await state.applyAuto()"))
    XCTAssertTrue(auto.text.contains("\"Auto adjust\""))
    XCTAssertTrue(auto.text.contains("\"editor-auto\""))
    XCTAssertTrue(auto.text.contains("state.autoInProgress"))
    XCTAssertFalse(auto.text.contains("primaryURL"), "PhotoKit/cloud RAWs must keep AUTO reachable")
    XCTAssertFalse(auto.text.contains("#if os("), "AUTO must be available on every Apple editor")
  }

  /// The app target's views and the editor views package, resolved relative
  /// to this file so the walk does not depend on the working directory.
  private func viewRoots() throws -> [URL] {
    let apple = URL(fileURLWithPath: #filePath)
      .deletingLastPathComponent()  // MapleCoreTests
      .deletingLastPathComponent()  // Tests
      .deletingLastPathComponent()  // MapleCore (package root)
      .deletingLastPathComponent()  // Packages
      .deletingLastPathComponent()  // apple
    let roots = ["Maple/Views", "Packages/MapleEditorUI/Sources/MapleEditorUI"]
      .map { apple.appendingPathComponent($0) }
      .filter { FileManager.default.fileExists(atPath: $0.path) }
    guard !roots.isEmpty else {
      throw XCTSkip("editor view sources not present next to the package — nothing to scan")
    }
    return roots
  }

  /// Every `.swift` file under the editor's view folders, as source text.
  private func viewSources() throws -> [(name: String, text: String)] {
    let sources = try viewRoots().flatMap { root -> [(name: String, text: String)] in
      let walker = try XCTUnwrap(
        FileManager.default.enumerator(at: root, includingPropertiesForKeys: nil))
      return try walker.compactMap { entry -> (name: String, text: String)? in
        guard let url = entry as? URL, url.pathExtension == "swift" else { return nil }
        return (url.lastPathComponent, try String(contentsOf: url, encoding: .utf8))
      }
    }
    XCTAssertGreaterThan(sources.count, 20, "view sources not found — did the path walk break?")
    return sources
  }

  func testSomeEditorViewInvokesResetToFactoryDefaults() throws {
    let callers = try viewSources()
      .filter { $0.text.contains("resetToFactoryDefaults()") }
      .map(\.name)
    XCTAssertFalse(
      callers.isEmpty,
      "RESET is unreachable: no editor view calls "
        + "EditorState.resetToFactoryDefaults()."
    )
  }

  /// The RESET control must carry a VoiceOver label and a stable identifier
  /// wherever it lives — an unlabelled button is effectively unreachable for
  /// assistive tech and for UI tests.
  func testResetControlIsLabelled() throws {
    let sources = try viewSources()
    for token in ["\"Reset all adjustments\"", "\"editor-panel-reset-all\""] {
      let hosts = sources.filter { $0.text.contains(token) }.map(\.name)
      XCTAssertFalse(
        hosts.isEmpty,
        "No editor view carries \(token) — RESET must stay "
          + "labelled and addressable (web uses the same wording)."
      )
    }
  }
}
