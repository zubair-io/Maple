// StallWatchdog.swift — main-thread stalls in release builds (#6467).
//
// A background thread asks the main queue to answer every 250 ms and times the
// answer in awake time (`SuspendingClock` stops while the Mac or phone
// sleeps). An answer that took 500 ms or more is a stall: it is recorded with
// what the UI was doing (`setActivity`), stalls of one activity within 5 s
// fold into one record that keeps the worst, the last 200 records are kept,
// and each new record is logged once under subsystem app.justmaple.aperture,
// category "stall". In the background nothing is timed (a suspended app's
// pings would read as stalls), and a ping that spans a change of activity or
// of foreground is discarded.

import Foundation
import os

public struct StallRecord: Sendable, Equatable {
  public let activity: String
  public let startedAt: Date
  public var worstMilliseconds: Int
  public var count: Int
}

public struct StallRecorder: Sendable {
  public static let thresholdMilliseconds = 500
  static let coalesceInterval: TimeInterval = 5
  static let maxRecords = 200

  public private(set) var records: [StallRecord] = []

  public init() {}

  /// Records a stall; true when it opened a new record rather than folding
  /// into the last one.
  @discardableResult
  public mutating func record(milliseconds: Int, activity: String, at now: Date) -> Bool {
    guard milliseconds >= Self.thresholdMilliseconds else { return false }
    if let last = records.last, last.activity == activity,
      now.timeIntervalSince(last.startedAt) < Self.coalesceInterval
    {
      records[records.count - 1].worstMilliseconds = max(last.worstMilliseconds, milliseconds)
      records[records.count - 1].count += 1
      return false
    }
    records.append(
      StallRecord(activity: activity, startedAt: now, worstMilliseconds: milliseconds, count: 1))
    if records.count > Self.maxRecords { records.removeFirst(records.count - Self.maxRecords) }
    return true
  }
}

public final class StallWatchdog: @unchecked Sendable {
  public static let shared = StallWatchdog()

  static let pingInterval: TimeInterval = 0.25

  private struct State {
    var recorder = StallRecorder()
    var activity = "launch"
    var isForeground = true
    var generation = 0
    var started = false
  }

  private let state = OSAllocatedUnfairLock(initialState: State())
  private let logger = Logger(subsystem: "app.justmaple.aperture", category: "stall")

  init() {}

  public var records: [StallRecord] { state.withLock { $0.recorder.records } }

  /// What the UI is doing now ("browse", "editing", …).
  public func setActivity(_ activity: String) {
    state.withLock {
      guard $0.activity != activity else { return }
      $0.activity = activity
      $0.generation += 1
    }
  }

  public func setForeground(_ isForeground: Bool) {
    state.withLock {
      guard $0.isForeground != isForeground else { return }
      $0.isForeground = isForeground
      $0.generation += 1
    }
  }

  public func start() {
    let first = state.withLock { state -> Bool in
      defer { state.started = true }
      return !state.started
    }
    guard first else { return }
    let thread = Thread { [self] in watch() }
    thread.name = "app.justmaple.aperture.stall-watchdog"
    thread.qualityOfService = .utility
    thread.start()
  }

  private func watch() {
    let clock = SuspendingClock()
    while true {
      Thread.sleep(forTimeInterval: Self.pingInterval)
      let sent = state.withLock { ($0.isForeground ? $0.activity : nil, $0.generation) }
      guard let activity = sent.0 else { continue }
      let answered = DispatchSemaphore(value: 0)
      let start = clock.now
      DispatchQueue.main.async { answered.signal() }
      answered.wait()
      let elapsed = clock.now - start
      let milliseconds = Int(
        elapsed.components.seconds * 1000 + elapsed.components.attoseconds / 1_000_000_000_000_000)
      let opened = state.withLock { state -> Bool in
        guard state.generation == sent.1 else { return false }
        return state.recorder.record(milliseconds: milliseconds, activity: activity, at: Date())
      }
      if opened {
        logger.warning(
          "stall \(milliseconds, privacy: .public) ms during \(activity, privacy: .public)")
      }
    }
  }
}
