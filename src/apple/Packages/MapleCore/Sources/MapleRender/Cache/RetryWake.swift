// RetryWake.swift — ends the waits between thumbnail retries early when the
// reason for them has probably passed: the app is in front again, or the
// network is back (#6860).

import Foundation
import Network
import os

final class RetryWake: Sendable {
  static let shared = RetryWake(observes: true)

  private let sleepers = OSAllocatedUnfairLock(initialState: [UUID: Task<Void, Error>]())
  private let monitor: NWPathMonitor?

  init(observes: Bool = false) {
    monitor = observes ? NWPathMonitor() : nil
    guard let monitor else { return }
    let wasOnline = OSAllocatedUnfairLock(initialState: true)
    monitor.pathUpdateHandler = { [weak self] path in
      let isOnline = path.status == .satisfied
      let isBack = wasOnline.withLock { online in
        defer { online = isOnline }
        return isOnline && !online
      }
      if isBack { self?.wake() }
    }
    monitor.start(queue: DispatchQueue(label: "app.justmaple.thumbnail-retry", qos: .utility))
    for name in [
      "UIApplicationDidBecomeActiveNotification", "NSApplicationDidBecomeActiveNotification",
    ] {
      NotificationCenter.default.addObserver(
        forName: Notification.Name(name), object: nil, queue: nil
      ) { [weak self] _ in self?.wake() }
    }
  }

  /// Sleeps for `duration`, or until `wake`. Throws only when cancelled.
  func sleep(for duration: Duration) async throws {
    try Task.checkCancellation()
    let sleeper = Task { try await Task.sleep(for: duration) }
    let id = UUID()
    sleepers.withLock { $0[id] = sleeper }
    defer { sleepers.withLock { $0[id] = nil } }
    await withTaskCancellationHandler {
      _ = await sleeper.result
    } onCancel: {
      sleeper.cancel()
    }
    try Task.checkCancellation()
  }

  func wake() {
    for sleeper in sleepers.withLock({ Array($0.values) }) { sleeper.cancel() }
  }
}
