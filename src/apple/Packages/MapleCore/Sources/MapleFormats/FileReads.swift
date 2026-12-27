// FileReads.swift — file work that may wait on a disk, a share or a cloud
// provider (#6860).
//
// A read that waits holds the thread it runs on. Swift concurrency has one
// thread per core for each priority, shared by the whole app, so a handful of
// reads that never return stop every other load. File work therefore runs on
// Dispatch threads, a limited number per folder, and a folder that has stopped
// answering is given no more of them until one of its reads returns.

import Foundation
import os

public enum FileReads {
  /// Runs `work`, which reads `url` or its sidecar and derivatives, and
  /// suspends the caller until it returns. Throws `FolderNotAnswering` when
  /// an earlier read of the same file, or of too many others in its folder, has
  /// been out too long.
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
    let place = try await tracker.place(for: url)
    do {
      let read = try tracker.begin(url)
      let result = try await BlockingWork.run(
        qos: qos, onSettled: { tracker.end(read, of: url) }, work)
      await tracker.leave(place, for: url)
      return result
    } catch {
      await tracker.leave(place, for: url)
      throw error
    }
  }

  public struct FolderNotAnswering: Error {}
}

/// The reads now running, by folder. One that has been out longer than
/// `patience` is overdue: it no longer counts towards the folder's `width`,
/// its file is not read again until it returns, and a folder with `limit`
/// such files is not read at all.
final class OverdueReads: Sendable {
  static let shared = OverdueReads(limit: 8, patience: .seconds(8))

  private struct Read {
    let file: String
    let start = ContinuousClock.now
  }
  private struct Folder {
    let places: BoundedAsyncSemaphore
    var visitors = 0
    var running: [UUID: Read] = [:]
    var isUnused: Bool { visitors == 0 && running.isEmpty }
  }

  private let limit: Int
  private let patience: Duration
  private let width: Int
  private let folders = OSAllocatedUnfairLock(initialState: [String: Folder]())

  init(limit: Int, patience: Duration, width: Int = 16) {
    self.limit = limit
    self.patience = patience
    self.width = width
  }

  func place(for url: URL) async throws -> BoundedAsyncSemaphore.Lease {
    try Task.checkCancellation()
    let places = update(url) { folder in
      folder.visitors += 1
      return folder.places
    }
    do {
      return try await places.lease(limit: patience)
    } catch {
      update(url) { $0.visitors -= 1 }
      throw error
    }
  }

  func leave(_ place: BoundedAsyncSemaphore.Lease, for url: URL) async {
    await place.end()
    update(url) { $0.visitors -= 1 }
  }

  func begin(_ url: URL) throws -> UUID {
    let read = Read(file: url.path)
    let id = UUID()
    let isAnswering = update(url) { folder in
      let overdue = Set(
        folder.running.values.filter { read.start - $0.start > patience }.map(\.file))
      guard overdue.count < limit, !overdue.contains(read.file) else { return false }
      folder.running[id] = read
      return true
    }
    guard isAnswering else { throw FileReads.FolderNotAnswering() }
    return id
  }

  func end(_ id: UUID, of url: URL) {
    update(url) { $0.running[id] = nil }
  }

  @discardableResult
  private func update<T: Sendable>(_ url: URL, _ change: @Sendable (inout Folder) -> T) -> T {
    let path = url.deletingLastPathComponent().path
    return folders.withLock { folders in
      var folder = folders[path] ?? Folder(places: BoundedAsyncSemaphore(value: width))
      let result = change(&folder)
      folders[path] = folder.isUnused ? nil : folder
      return result
    }
  }
}
