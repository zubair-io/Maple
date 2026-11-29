// SourceRestore.swift — cold-start restore of the last-used source.
//
// The shell supplies the actions. Those that start a load hand back the task
// carrying it, and `run` awaits that task, so `run` returning normally means the
// grid has settled and queued document / deep-link opens can be released without
// a late load replacing them. An action that drops its task no longer compiles.
//
// The wait is bounded: an offline server or a slow share must not hold a queued
// open for as long as its request takes to give up. When the bound passes, `run`
// returns while the load is still running and hands back a completion the shell
// uses to supersede that load once it really opens the queued file.

import Foundation

@MainActor
public struct SourceRestoreActions {
  public var openFolder: @MainActor (_ url: URL, _ bookmark: Data) async -> Void
  public var connectSMB: @MainActor (_ share: SMBCredentialStore.SavedShare) -> Task<Void, Never>?
  public var loadCloudLibrary:
    @MainActor (_ serverID: URL, _ folderID: String, _ libraryPath: String) -> Task<Void, Never>?
  public var cloudLibraryHasFileAccess: @MainActor (_ serverID: URL) async -> Bool
  public var openAllSourcesTimeline: @MainActor () -> Task<Void, Never>?
  public var autoPickInitialSource: @MainActor () async -> Void

  public init(
    openFolder: @escaping @MainActor (URL, Data) async -> Void,
    connectSMB: @escaping @MainActor (SMBCredentialStore.SavedShare) -> Task<Void, Never>?,
    loadCloudLibrary: @escaping @MainActor (URL, String, String) -> Task<Void, Never>?,
    cloudLibraryHasFileAccess: @escaping @MainActor (URL) async -> Bool,
    openAllSourcesTimeline: @escaping @MainActor () -> Task<Void, Never>?,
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

/// The restore one window started: what cancels it and what waits for it. Each
/// shell owns its own handle, so a source picked in one window never cancels the
/// restore of another.
@MainActor
public final class SourceRestoreHandle {
  fileprivate var load: Task<Void, Never>?
  private var waiters: [UUID: AsyncStream<Void>.Continuation] = [:]

  public init() {}

  /// Cancels the restore if it is still running, because something else is taking
  /// over the grid: a source the user picked, or a file they opened. Loads check
  /// for cancellation before they touch the shell, so a result that arrives
  /// afterwards is dropped. The handle forgets the restore and releases anyone
  /// waiting for it: a cancelled load can still take a long time to return. A call
  /// from inside a restore (its own loaders, the replay after a sign-in) is not the
  /// user choosing anything and does nothing.
  public func supersede() {
    guard !SourceRestoreScope.isRestoring else { return }
    load?.cancel()
    load = nil
    for waiter in waiters.values { waiter.yield() }
  }

  /// Returns when the restore that is running has finished, was superseded, or after
  /// `cap`. Unlike `SourceRestore.run`, which releases queued documents after
  /// `queuedOpenWait`, this follows the restore to its end: an image deep link has
  /// nothing to open until it is done.
  public func waitForRunningRestore(upTo cap: Duration = SourceRestore.imageLinkWait) async {
    guard let load else { return }
    let (signals, signal) = AsyncStream.makeStream(of: Void.self)
    let id = UUID()
    waiters[id] = signal
    let watcher = Task {
      await load.value
      signal.yield()
    }
    let timer = Task {
      try? await Task.sleep(for: cap)
      if !Task.isCancelled { signal.yield() }
    }
    await withTaskCancellationHandler {
      for await _ in signals { return }
    } onCancel: {
      signal.yield()
    }
    waiters[id] = nil
    watcher.cancel()
    timer.cancel()
  }

  fileprivate func start(_ load: Task<Void, Never>) { self.load = load }

  fileprivate func cancelAndForget(_ load: Task<Void, Never>) {
    load.cancel()
    if self.load == load { self.load = nil }
  }
}

@MainActor
public enum SourceRestore {
  /// How long a queued Open-With file or deep link waits for the restored source.
  public static let queuedOpenWait: Duration = .seconds(3)

  /// The longest an image deep link waits for the restore itself, which it cannot
  /// resolve without: the library it names arrives with the restored source.
  public static let imageLinkWait: Duration = .seconds(30)

  private enum Outcome {
    case finished, timedOut, cancelled
  }

  /// Returns when the restored source has finished loading, when `queuedOpenWait`
  /// has passed, or when the caller is cancelled, whichever comes first. The timer
  /// is cancelled when it loses the race; the load is cancelled only when the
  /// caller is or the handle is superseded, and otherwise keeps running so a slow
  /// library still appears.
  ///
  /// Two runs, or a run and a user pick, can overlap at every `await`. The
  /// unreachable-folder slot is written only when empty, so a second run never
  /// replaces what the first remembered, and the one clear that follows an `await`
  /// is conditional on the selection still being the one it read. Every other
  /// change is made right after a synchronous read. A handle refers to the last
  /// run started with it.
  public static func run(
    _ actions: SourceRestoreActions, handle: SourceRestoreHandle,
    defaults: UserDefaults = .standard,
    queuedOpenWait wait: Duration = SourceRestore.queuedOpenWait
  ) async {
    await SourceRestoreScope.$isRestoring.withValue(true) {
      let (outcomes, signal) = AsyncStream.makeStream(of: Outcome.self)
      let load = Task { @MainActor in
        await restore(actions, defaults: defaults)
        signal.yield(.finished)
      }
      handle.start(load)
      let timer = Task {
        try? await Task.sleep(for: wait)
        if !Task.isCancelled { signal.yield(.timedOut) }
      }
      let outcome = await withTaskCancellationHandler {
        for await outcome in outcomes { return outcome }
        return .cancelled
      } onCancel: {
        signal.yield(.cancelled)
      }
      timer.cancel()
      if outcome == .cancelled { handle.cancelAndForget(load) }
    }
  }

  /// Awaits a load's task and cancels it if the awaiting restore is cancelled.
  public static func finish(_ task: Task<Void, Never>?) async {
    guard let task else { return }
    await withTaskCancellationHandler {
      await task.value
    } onCancel: {
      task.cancel()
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
      await finish(actions.connectSMB(share))
    case .cloudLibrary(let serverID, let folderID, let libraryPath):
      let hasFileAccess = await actions.cloudLibraryHasFileAccess(serverID)
      guard !Task.isCancelled else { return }
      guard hasFileAccess else {
        SourceSelectionStore.clear(ifStill: selection, from: defaults)
        await finish(actions.openAllSourcesTimeline())
        return
      }
      await finish(actions.loadCloudLibrary(serverID, folderID, libraryPath))
    }
  }
}

/// Where the launch fallback sends the user when nothing was saved or what was
/// saved cannot be restored.
public enum LaunchFallbackChoice: Equatable, Sendable {
  case cloudLibrary(serverID: URL, folderID: String, libraryPath: String)
  case folder(SavedFolder)
  case timeline
  case photos
}

extension SourceRestore {
  /// The launch fallback order: the first registered cloud library, else the most
  /// recently opened saved folder that opens, else the cross-source Timeline for a
  /// member with no browse surface anywhere (#2899: restricted members land there),
  /// else Photos. The shell resolves the cloud inputs (sign-in, network) and
  /// performs the choice; the order lives here.
  public static func launchFallbackChoice(
    firstCloudLibrary: (serverID: URL, folderID: String, libraryPath: String)?,
    sawRestrictedServer: Bool,
    defaults: UserDefaults = .standard
  ) -> LaunchFallbackChoice {
    if let library = firstCloudLibrary {
      return .cloudLibrary(
        serverID: library.serverID, folderID: library.folderID, libraryPath: library.libraryPath)
    }
    if let folder = SavedFolderBookmark.mostRecentUsableFolder(defaults: defaults) {
      return .folder(folder)
    }
    return sawRestrictedServer ? .timeline : .photos
  }
}
