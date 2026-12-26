// Puts the app into one browse state for tools/design-audit/browse (DEBUG only).
// MAPLE_DESIGN_AUDIT is a screens.json "app" object; MAPLE_DESIGN_AUDIT_ROOT is
// the staged library. The suite runs a copy under its own bundle identifier so
// these folders never reach the everyday app's recent list.

#if DEBUG
  import SwiftUI
  @testable import MapleCore
  #if os(macOS)
    import AppKit
  #else
    import MapleDJI
  #endif

  struct DesignAuditState: Decodable {
    let folder: String
    let select: [String]?
    let selecting: Bool?
    let open: String?
    let edit: String?
    let query: String?
    /// "list" for the List; any other screen is put back to the grid.
    let view: String?
    /// A moment of a drone import to hold, from `DJIDroneSession.PretendScene`.
    let drone: String?
    /// Keys of the screen's state this hook can't put the app into yet.
    let unsupported: [String]

    private static let supportedKeys: Set<String> = [
      "folder", "select", "selecting", "open", "edit", "query", "view", "drone",
    ]

    private enum Keys: String, CodingKey {
      case folder, select, selecting, open, edit, query, view, drone
    }

    init(from decoder: Decoder) throws {
      let c = try decoder.container(keyedBy: Keys.self)
      folder = try c.decode(String.self, forKey: .folder)
      select = try c.decodeIfPresent([String].self, forKey: .select)
      selecting = try c.decodeIfPresent(Bool.self, forKey: .selecting)
      open = try c.decodeIfPresent(String.self, forKey: .open)
      edit = try c.decodeIfPresent(String.self, forKey: .edit)
      query = try c.decodeIfPresent(String.self, forKey: .query)
      view = try c.decodeIfPresent(String.self, forKey: .view)
      drone = try c.decodeIfPresent(String.self, forKey: .drone)
      unsupported = []
    }

    private init(_ s: Self, unsupported: [String]) {
      (folder, select, selecting, open, edit, query, view, drone) = (
        s.folder, s.select, s.selecting, s.open, s.edit, s.query, s.view, s.drone
      )
      self.unsupported = unsupported
    }

    static var current: (state: Self, root: URL)? {
      let env = ProcessInfo.processInfo.environment
      guard let json = env["MAPLE_DESIGN_AUDIT"]?.data(using: .utf8),
        let root = env["MAPLE_DESIGN_AUDIT_ROOT"],
        let state = try? JSONDecoder().decode(Self.self, from: json),
        let keys = (try? JSONSerialization.jsonObject(with: json)) as? [String: Any]
      else { return nil }
      let unsupported = keys.keys.filter { !supportedKeys.contains($0) }.sorted()
      return (Self(state, unsupported: unsupported), URL(fileURLWithPath: root, isDirectory: true))
    }
  }

  /// SwiftUI can restart the launch task (the window resize relays the shell
  /// out); the second start must not race the first.
  @MainActor private var designAuditStarted = false

  @MainActor
  extension AppShell {
    func loadDesignAuditStateIfPresent() async -> Bool {
      guard let (state, root) = DesignAuditState.current else { return false }
      guard !designAuditStarted else { return true }
      designAuditStarted = true
      do {
        let notes = try await applyDesignAuditState(state, root: root)
        let ready = root.deletingLastPathComponent().appendingPathComponent("ready")
        try? Data(notes.joined(separator: "\n").utf8).write(to: ready)
      } catch {}
      return true
    }

    /// Returns what the state asked for that the app could not show.
    private func applyDesignAuditState(_ state: DesignAuditState, root: URL) async throws
      -> [String]
    {
      sizeDesignAuditWindow()
      let parts = state.folder.split(separator: "/").map(String.init)
      guard let top = parts.first else { return ["folder is empty"] }
      // The top folder becomes the source so the sidebar root matches a user-added folder.
      loadFolder(url: root.appendingPathComponent(top, isDirectory: true))
      guard try await waitForListing() else { return ["\(top) never listed"] }
      if parts.count > 1 {
        for _ in 0..<50 where currentRootBookmark == nil {
          try await Task.sleep(for: .milliseconds(100))
        }
        navigateFolder(root.appendingPathComponent(state.folder, isDirectory: true))
        try await Task.sleep(for: .milliseconds(300))
        guard try await waitForListing() else { return ["\(state.folder) never listed"] }
      }
      let assetsByStem = Dictionary(
        browseVM.assets.compactMap { a in
          a.primaryURL.map { ($0.deletingPathExtension().lastPathComponent, a) }
        },
        uniquingKeysWith: { first, _ in first })
      let named = (state.select ?? []) + [state.open, state.edit].compactMap { $0 }
      let missing = named.filter { assetsByStem[$0] == nil }.map { "no photo named \($0)" }
      browseVM.setQuery(state.query ?? "", remember: false)
      browseVM.setArrangement(
        browseVM.arrangement.laidOut(as: state.view == "list" ? .list : .grid))
      let stems = Set(state.select ?? [])
      if state.selecting == true || stems.count > 1 { browseVM.enterSelectMode() }
      if !stems.isEmpty {
        browseVM.selectedIDs = Set(stems.compactMap { assetsByStem[$0]?.id })
        browseVM.selectedID = state.select?.first.flatMap { assetsByStem[$0]?.id }
      }
      if let name = state.open ?? state.edit, let asset = assetsByStem[name] {
        openEditor(for: asset)
        if state.edit != nil {
          try await Task.sleep(for: .milliseconds(600))
          mode = .editing
        }
      }
      let droneNotes = try await holdDroneScene(state.drone)
      try await Task.sleep(for: .seconds(2))
      sizeDesignAuditWindow()
      try await Task.sleep(for: .milliseconds(300))
      return state.unsupported.map { "\($0) is not supported by the hook yet" } + missing
        + droneNotes
    }

    private func holdDroneScene(_ name: String?) async throws -> [String] {
      guard let name else { return [] }
      #if os(iOS)
        guard let scene = DJIDroneSession.PretendScene(rawValue: name),
          let folder = browseVM.currentFolderURL
        else { return ["no drone scene named \(name)"] }
        let session = try await DJIDroneSession.pretend(scene, into: folder)
        openDronePanel(into: folder) { session }
        if scene == .videos { dronePanel.model?.openVideos() }
        return []
      #else
        return ["the drone import is iPhone and iPad only"]
      #endif
    }

    private func sizeDesignAuditWindow() {
      #if os(macOS)
        guard let window = NSApp.windows.first(where: { $0.isVisible }) ?? NSApp.windows.first
        else { return }
        window.setContentSize(NSSize(width: 1512, height: 982))
        window.setFrameOrigin(NSPoint(x: 0, y: 0))
      #endif
    }

    private func waitForListing() async throws -> Bool {
      for _ in 0..<40 where browseVM.assets.isEmpty && browseVM.subfolders.isEmpty {
        try await Task.sleep(for: .milliseconds(100))
      }
      return !(browseVM.assets.isEmpty && browseVM.subfolders.isEmpty)
    }
  }
#endif
