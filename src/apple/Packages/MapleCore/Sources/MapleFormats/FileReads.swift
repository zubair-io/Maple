// FileReads.swift — file work that may wait on a disk, a share or a cloud
// provider (#6860).
//
// A read that waits holds the thread it runs on. Swift concurrency has one
// thread per core for each priority, shared by the whole app, so a handful of
// reads that never return stop every other load. File work therefore runs on
// Dispatch threads, and a folder that has stopped answering is given no more
// of them until one of its reads returns.

import Foundation
import os

public enum FileReads {
  /// Runs `work`, which reads `url` or its sidecar and derivatives, and
  /// suspends the caller until it returns. Throws `FolderNotAnswering` when
  /// too many earlier reads in the same folder are still out.
  public static func run<T: Sendable>(
    _ url: URL, qos: DispatchQoS.QoSClass = .userInitiated,
    _ work: @escaping @Sendable () throws -> T
  ) async throws -> T {
    try await run(url, qos: qos, tracker: .shared, work)
  }

  static func run<T: Sendable>(
    _ url: URL, qos: DispatchQoS.QoSClass = .userInitiated, tracker: OverdueReads,
    _ work: @escaping @Sendable () throws -> T
  ) async throws -> T {
    let folder = url.deletingLastPathComponent().path
    try Task.checkCancellation()
    let read = try tracker.begin(in: folder)
    return try await BlockingWork.run(qos: qos, onSettled: { tracker.end(read, in: folder) }, work)
  }

  public struct FolderNotAnswering: Error {}
}

/// The reads now running, by folder. One that has been out longer than
/// `patience` is overdue.
final class OverdueReads: Sendable {
  static let shared = OverdueReads(limit: 8, patience: .seconds(8))

  private let limit: Int
  private let patience: Duration
  private let running = OSAllocatedUnfairLock(
    initialState: [String: [UUID: ContinuousClock.Instant]]())

  init(limit: Int, patience: Duration) {
    self.limit = limit
    self.patience = patience
  }

  func begin(in folder: String) throws -> UUID {
    let id = UUID()
    let now = ContinuousClock.now
    let begun = running.withLock { running in
      let overdue = running[folder]?.values.count { now - $0 > patience } ?? 0
      guard overdue < limit else { return false }
      running[folder, default: [:]][id] = now
      return true
    }
    guard begun else { throw FileReads.FolderNotAnswering() }
    return id
  }

  func end(_ id: UUID, in folder: String) {
    running.withLock { running in
      running[folder]?[id] = nil
      if running[folder]?.isEmpty == true { running[folder] = nil }
    }
  }
}
