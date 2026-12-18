// AppShell+DesignAudit.swift — puts the app into one browse state for the
// design audit suite (tools/design-audit/browse). DEBUG only.
//
// The suite launches the app with MAPLE_DESIGN_AUDIT, a JSON object from
// screens.json ("folder", "select", "selecting", "open", "edit"), and
// MAPLE_DESIGN_AUDIT_ROOT, the staged fixture library. The suite runs an
// unsandboxed copy under its own bundle identifier (audit-copy.sh), so the
// folders it opens never reach the everyday app's recent list. The window takes the design's desktop size, the folder opens
// through the production folder path, and a `ready` file beside the library
// tells the suite the state is drawn.

#if DEBUG
  import SwiftUI
  @testable import MapleCore
  #if os(macOS)
    import AppKit
  #endif

  struct DesignAuditState: Decodable {
    var folder: String
    var select: [String]?
    var selecting: Bool?
    var open: String?
    var edit: String?

    static var current: (state: Self, root: URL)? {
      let env = ProcessInfo.processInfo.environment
      guard let json = env["MAPLE_DESIGN_AUDIT"]?.data(using: .utf8),
        let root = env["MAPLE_DESIGN_AUDIT_ROOT"],
        let state = try? JSONDecoder().decode(Self.self, from: json)
      else { return nil }
      return (state, URL(fileURLWithPath: root, isDirectory: true))
    }
  }

  @MainActor
  extension AppShell {
    /// Returns `true` when a design audit state was requested and applied.
    func loadDesignAuditStateIfPresent() async -> Bool {
      guard let (state, root) = DesignAuditState.current else { return false }
      #if os(macOS)
        if let window = NSApp.windows.first(where: { $0.isVisible }) ?? NSApp.windows.first {
          window.setContentSize(NSSize(width: 1512, height: 982))
          window.setFrameOrigin(NSPoint(x: 0, y: 0))
        }
      #endif
      // Open the library's top folder as the source, as a person adds it,
      // then step down to the screen's folder through the sub-folder path.
      let parts = state.folder.split(separator: "/").map(String.init)
      let source = root.appendingPathComponent(parts[0], isDirectory: true)
      loadFolder(url: source)
      await waitForAssets()
      if parts.count > 1 {
        for _ in 0..<50 where currentRootBookmark == nil {
          try? await Task.sleep(for: .milliseconds(100))
        }
        navigateFolder(root.appendingPathComponent(state.folder, isDirectory: true))
        try? await Task.sleep(for: .milliseconds(300))
        await waitForAssets()
      }
      let stems = Set(state.select ?? [])
      let assetsByStem = Dictionary(
        browseVM.assets.compactMap { a in
          a.primaryURL.map { ($0.deletingPathExtension().lastPathComponent, a) }
        },
        uniquingKeysWith: { first, _ in first })
      if state.selecting == true || stems.count > 1 { browseVM.enterSelectMode() }
      if !stems.isEmpty {
        browseVM.selectedIDs = Set(stems.compactMap { assetsByStem[$0]?.id })
        browseVM.selectedID = state.select?.first.flatMap { assetsByStem[$0]?.id }
      }
      if let name = state.open ?? state.edit, let asset = assetsByStem[name] {
        openEditor(for: asset)
        if state.edit != nil {
          try? await Task.sleep(for: .milliseconds(600))
          mode = .editing
        }
      }
      try? await Task.sleep(for: .seconds(2))
      let ready = root.deletingLastPathComponent().appendingPathComponent("ready")
      try? Data().write(to: ready)
      return true
    }

    private func waitForAssets() async {
      for _ in 0..<40 where browseVM.assets.isEmpty {
        try? await Task.sleep(for: .milliseconds(100))
      }
    }
  }
#endif
