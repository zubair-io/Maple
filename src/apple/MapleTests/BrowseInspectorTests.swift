#if os(macOS)
  import AppKit
  import MapleCore
  import SwiftUI
  import XCTest

  @testable import MapleLibraryUI

  /// The folder screen's Info pane saves what it edits (#6802).
  @MainActor
  final class BrowseInspectorTests: XCTestCase {
    func testARatingMadeInThePaneReachesTheSidecar() async throws {
      let folder = FileManager.default.temporaryDirectory
        .appendingPathComponent("inspector-\(UUID().uuidString)")
      try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
      defer { try? FileManager.default.removeItem(at: folder) }
      let photo = folder.appendingPathComponent("a.jpg")
      try Data([0xFF, 0xD8]).write(to: photo)
      let saved = CullingState(stars: 0, flag: .pick)
      try await XMPSidecarStore(rawURL: photo).writeConfirmed(model: .default, culling: saved)

      let session = EditSession(asset: AssetRef(url: photo))
      await session.loadCullingForBrowse()
      let host = NSHostingView(rootView: BrowseInspector(session: session))
      let window = NSWindow(
        contentRect: NSRect(x: 0, y: 0, width: 280, height: 600), styleMask: [],
        backing: .buffered, defer: false)
      window.isReleasedWhenClosed = false
      window.contentView = host
      host.layoutSubtreeIfNeeded()
      session.culling.stars = 4

      let stored = try await sidecar(of: photo) { $0.stars == 4 }
      XCTAssertEqual(stored?.stars, 4)
      XCTAssertEqual(stored?.flag, .pick)
      window.contentView = nil
    }

    private func sidecar(
      of photo: URL, until isDone: (CullingState) -> Bool
    ) async throws -> CullingState? {
      for _ in 0..<100 {
        let read = try await XMPSidecarStore(rawURL: photo).loadIfPresent()?.1
        if let read, isDone(read) { return read }
        try await Task.sleep(for: .milliseconds(100))
      }
      return try await XMPSidecarStore(rawURL: photo).loadIfPresent()?.1
    }
  }
#endif
