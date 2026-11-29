// SourceRestore.swift — cold-start restore of the last-used source.
//
// The shell supplies the actions; each one returns only once its source has
// actually finished loading, so `run` returning means the grid has settled and
// queued document / deep-link opens can be released without a late load
// replacing them.

import Foundation

@MainActor
public struct SourceRestoreActions {
  public var openFolder: @MainActor (_ url: URL, _ bookmark: Data) async -> Void
  public var connectSMB: @MainActor (_ share: SMBCredentialStore.SavedShare) async -> Void
  public var loadCloudLibrary:
    @MainActor (_ serverID: URL, _ folderID: String, _ libraryPath: String) async -> Void
  public var cloudLibraryHasFileAccess: @MainActor (_ serverID: URL) async -> Bool
  public var openAllSourcesTimeline: @MainActor () async -> Void
  public var autoPickInitialSource: @MainActor () async -> Void

  public init(
    openFolder: @escaping @MainActor (URL, Data) async -> Void,
    connectSMB: @escaping @MainActor (SMBCredentialStore.SavedShare) async -> Void,
    loadCloudLibrary: @escaping @MainActor (URL, String, String) async -> Void,
    cloudLibraryHasFileAccess: @escaping @MainActor (URL) async -> Bool,
    openAllSourcesTimeline: @escaping @MainActor () async -> Void,
    autoPickInitialSource: @escaping @MainActor () async -> Void
  ) {
    self.openFolder = openFolder
    self.connectSMB = connectSMB
    self.loadCloudLibrary = loadCloudLibrary
    self.cloudLibraryHasFileAccess = cloudLibraryHasFileAccess
    self.openAllSourcesTimeline = openAllSourcesTimeline
    self.autoPickInitialSource = autoPickInitialSource
  }
}

@MainActor
public enum SourceRestore {
  /// Two runs, or a run and a user pick, can overlap at every `await`. The slot is
  /// written only when empty, so a second run never replaces what the first
  /// remembered, and the one clear that follows an `await` is conditional on the
  /// selection still being the one it read. Every other change is made right after
  /// a synchronous read.
  public static func run(
    _ actions: SourceRestoreActions, defaults: UserDefaults = .standard
  ) async {
    await SourceRestoreScope.$isRestoring.withValue(true) {
      await restore(actions, defaults: defaults)
    }
  }

  /// Runs `body` as part of a restore: the selections it persists do not count as
  /// the user choosing a source. For loads a restore replays later, such as the
  /// one that follows a sign-in.
  public static func asRestore<Result>(_ body: () -> Result) -> Result {
    SourceRestoreScope.$isRestoring.withValue(true, operation: body)
  }

  private static func restore(_ actions: SourceRestoreActions, defaults: UserDefaults) async {
    if let bookmark = SourceSelectionStore.loadUnreachableFolder(from: defaults) {
      switch SavedFolderBookmark.resolve(bookmark, defaults: defaults, isUnattended: true) {
      case .resolved(let url, let current):
        SourceSelectionStore.save(.filesystem(bookmark: current), to: defaults)
        SourceSelectionStore.clearUnreachableFolder(from: defaults)
        await actions.openFolder(url, current)
        return
      case .unavailable:
        break
      case .invalid:
        SourceSelectionStore.clearUnreachableFolder(from: defaults)
      }
    }
    guard let selection = SourceSelectionStore.load(from: defaults) else {
      await actions.autoPickInitialSource()
      return
    }
    switch selection {
    case .filesystem(let bookmark):
      switch SavedFolderBookmark.resolve(bookmark, defaults: defaults, isUnattended: true) {
      case .resolved(let url, let current):
        await actions.openFolder(url, current)
      case .unavailable:
        if SourceSelectionStore.loadUnreachableFolder(from: defaults) == nil {
          SourceSelectionStore.saveUnreachableFolder(bookmark, to: defaults)
        }
        await actions.autoPickInitialSource()
      case .invalid:
        SourceSelectionStore.clear(ifStill: selection, from: defaults)
        await actions.autoPickInitialSource()
      }
    case .photoKit, .photoKitFilter:
      // Photos is never auto-loaded on cold start; the user clicks a filter.
      await actions.autoPickInitialSource()
    case .smb(let share):
      await actions.connectSMB(share)
    case .cloudLibrary(let serverID, let folderID, let libraryPath):
      guard await actions.cloudLibraryHasFileAccess(serverID) else {
        SourceSelectionStore.clear(ifStill: selection, from: defaults)
        await actions.openAllSourcesTimeline()
        return
      }
      await actions.loadCloudLibrary(serverID, folderID, libraryPath)
    }
  }
}
