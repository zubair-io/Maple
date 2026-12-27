import Foundation
import os

extension BoundedAsyncSemaphore {
  /// A permit that goes back by itself after `limit`, so work that never ends
  /// does not keep a place from the work waiting behind it (#6860).
  package nonisolated func lease(
    priority: Priority = .standard, rankKey: String? = nil, limit: Duration,
    onExpiry: @escaping @Sendable () async -> Void = {}
  ) async throws -> Lease {
    try await acquire(priority: priority, rankKey: rankKey)
    return Lease(self, limit: limit, onExpiry: onExpiry)
  }

  package final class Lease: Sendable {
    private let semaphore: BoundedAsyncSemaphore
    private let expiry = OSAllocatedUnfairLock<Task<Void, Never>?>(initialState: nil)

    fileprivate init(
      _ semaphore: BoundedAsyncSemaphore, limit: Duration,
      onExpiry: @escaping @Sendable () async -> Void
    ) {
      self.semaphore = semaphore
      expiry.withLock {
        $0 = Task { [self] in
          guard (try? await Task.sleep(for: limit)) != nil else { return }
          if await end() { await onExpiry() }
        }
      }
    }

    package var isOver: Bool { expiry.withLock { $0 == nil } }

    /// Gives the permit back, once however often it is called.
    @discardableResult
    package func end() async -> Bool {
      let ended = expiry.withLock { expiry -> Bool in
        guard let running = expiry else { return false }
        running.cancel()
        expiry = nil
        return true
      }
      if ended { await semaphore.release() }
      return ended
    }
  }
}
