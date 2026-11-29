import Foundation

@testable import MapleCore

@MainActor
final class SourceRestoreGate {
  private var continuations: [CheckedContinuation<Void, Never>] = []
  var waitingCount: Int { continuations.count }
  var isWaiting: Bool { !continuations.isEmpty }

  func wait() async {
    await withCheckedContinuation { continuations.append($0) }
  }

  func open() {
    let waiting = continuations
    continuations = []
    for continuation in waiting { continuation.resume() }
  }
}

@MainActor
final class SourceRestoreRecorder {
  var calls: [String] = []
  var cloudAccess = true
  var cloudAccessGate: SourceRestoreGate?
  var onAutoPick: () -> Void = {}
  let gate = SourceRestoreGate()
  var delaysEveryAction = true

  func record(_ call: String) async {
    calls.append(call)
    if delaysEveryAction { await gate.wait() }
  }

  var actions: SourceRestoreActions {
    SourceRestoreActions(
      openFolder: { [self] url, bookmark in
        await record("openFolder:\(url.lastPathComponent):\(bookmark.count)")
      },
      connectSMB: { [self] share in Task { await record("connectSMB:\(share.host)") } },
      loadCloudLibrary: { [self] _, folderID, path in
        Task { await record("loadCloudLibrary:\(folderID):\(path)") }
      },
      cloudLibraryHasFileAccess: { [self] _ in
        await cloudAccessGate?.wait()
        return cloudAccess
      },
      openAllSourcesTimeline: { [self] in Task { await record("timeline") } },
      autoPickInitialSource: { [self] in
        onAutoPick()
        await record("autoPick")
      }
    )
  }
}
