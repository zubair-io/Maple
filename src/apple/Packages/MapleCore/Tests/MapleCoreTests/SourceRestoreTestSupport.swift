import Foundation

@testable import MapleCore
@testable import MapleLibrary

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
      openImmich: { [self] server, _ in Task { await record("openImmich:\(server.host ?? "")") } },
      autoPickInitialSource: { [self] in
        onAutoPick()
        await record("autoPick")
      }
    )
  }
}
