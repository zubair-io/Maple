#if os(macOS)
  import AppKit
  import MapleCore
  import SwiftUI
  import XCTest

  @testable import MapleLibraryUI

  /// The folder screen's Info pane saves what it edits (#6802).
  @MainActor
  final class BrowseInspectorTests: XCTestCase {
    /// The photo starts with no session, as in the Rust grid.
    func testARatingMadeInThePaneReachesTheSidecar() async throws {
      let folder = FileManager.default.temporaryDirectory
        .appendingPathComponent("inspector-\(UUID().uuidString)")
      try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
      defer { try? FileManager.default.removeItem(at: folder) }
      let photo = folder.appendingPathComponent("a.jpg")
      try Data([0xFF, 0xD8]).write(to: photo)
      let saved = CullingState(stars: 0, flag: .pick)
      try await XMPSidecarStore(rawURL: photo).writeConfirmed(model: .default, culling: saved)

      let asset = AssetRef(url: photo)
      let shell = Shell()
      let window = NSWindow(
        contentRect: NSRect(x: 0, y: 0, width: 280, height: 600), styleMask: [],
        backing: .buffered, defer: false)
      window.isReleasedWhenClosed = false
      window.contentView = NSHostingView(rootView: Pane(shell: shell, asset: asset))
      window.contentView?.layoutSubtreeIfNeeded()
      for _ in 0..<100 where shell.sessions[asset.id] == nil {
        try await Task.sleep(for: .milliseconds(50))
      }
      let session = try XCTUnwrap(shell.sessions[asset.id])
      XCTAssertEqual(shell.primed, [asset.id])
      session.culling.stars = 4

      let stored = try await sidecar(of: photo) { $0.stars == 4 }
      XCTAssertEqual(stored?.stars, 4)
      XCTAssertEqual(stored?.flag, .pick)
      window.contentView = nil
    }

    @Observable @MainActor
    final class Shell {
      var sessions: [AssetRef.ID: EditSession] = [:]
      @ObservationIgnored let buffer = BrowseSessionBuffer<AssetRef.ID, EditSession>()
      @ObservationIgnored var primed: [AssetRef.ID] = []

      func prime(_ asset: AssetRef) async {
        primed.append(asset.id)
        let session = EditSession(asset: asset)
        buffer.stage(session, for: asset.id)
        await session.loadCullingForBrowse()
      }
    }

    private struct Pane: View {
      @Bindable var shell: Shell
      let asset: AssetRef

      var body: some View {
        BrowseInspector(
          asset: asset, sessions: $shell.sessions, sessionBuffer: shell.buffer,
          onPrime: { await shell.prime($0) })
      }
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
