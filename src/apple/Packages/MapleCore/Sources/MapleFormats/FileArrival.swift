// FileArrival.swift — files a cloud provider lists but has not downloaded
// (#6860).
//
// iCloud Drive and other File Providers show such a file with its real name
// and size, and any read of it waits for the download. Asking first lets a
// thumbnail wait for the download without holding a thread or a place in any
// queue.

import Foundation

public struct FileArrival: Sendable {
  /// Whether the file's bytes are on this device. A missing file counts as
  /// here: reading it fails at once instead of waiting.
  package let isHere: @Sendable (URL) -> Bool
  package let download: @Sendable (URL) async throws -> Void

  package init(
    isHere: @escaping @Sendable (URL) -> Bool,
    download: @escaping @Sendable (URL) async throws -> Void
  ) {
    self.isHere = isHere
    self.download = download
  }

  public static let system = FileArrival(
    isHere: { isOnDevice($0) }, download: { try await coordinatedDownload(of: $0) })

  /// Requests the download of each of `urls` that is not on this device and
  /// returns once all are. Cancelling stops the wait.
  package func wait(for urls: [URL]) async throws {
    guard let first = urls.first else { return }
    let isHere = isHere
    let missing = try await FileReads.run(first) { urls.filter { !isHere($0) } }
    for url in missing {
      try Task.checkCancellation()
      try await download(url)
    }
  }

  package static func isOnDevice(_ url: URL) -> Bool {
    PlainFileStat.isDataless(atPath: url.path) != true
  }

  /// The longest wait for one download. A caller that still wants the file
  /// asks again, which also renews a request a provider has lost.
  private static let limit = Duration.seconds(300)

  private static func coordinatedDownload(of url: URL) async throws {
    // iCloud keeps downloading after the wait below is given up; other
    // providers refuse this call and start with the coordinated read.
    try? FileManager.default.startDownloadingUbiquitousItem(at: url)
    let request = CoordinatedRead()
    try await withThrowingTaskGroup(of: Void.self) { group in
      group.addTask { try await request.run(url) }
      group.addTask {
        try await Task.sleep(for: limit)
        throw CocoaError(.ubiquitousFileUnavailable)
      }
      defer { group.cancelAll() }
      try await group.next()
    }
  }
}

/// One coordinated read, which makes any File Provider fetch the file. It
/// waits on the provider, not on a thread.
private final class CoordinatedRead: @unchecked Sendable {
  private let coordinator = NSFileCoordinator()
  private let queue = OperationQueue()

  func run(_ url: URL) async throws {
    try await withTaskCancellationHandler {
      try await withCheckedThrowingContinuation { (done: CheckedContinuation<Void, Error>) in
        coordinator.coordinate(
          with: [.readingIntent(with: url, options: .withoutChanges)], queue: queue
        ) { error in
          if let error { done.resume(throwing: error) } else { done.resume() }
        }
        // A cancel that came before the request had nothing to stop.
        if Task.isCancelled { coordinator.cancel() }
      }
    } onCancel: {
      coordinator.cancel()
    }
  }
}
