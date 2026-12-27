// ThumbnailFetchGate.swift — bounds concurrent thumbnail fetches for a
// single backend (PhotoKit or cloud) and coalesces duplicate in-flight
// requests for the same key.
//
// #2528: the browse grid's local path is already concurrency-gated
// (`ThumbnailLoader.acquireDecodeSlot`/`maxConcurrentDecodes`), but the
// PhotoKit and cloud fetch paths in `ThumbnailProvider` (app target) had no
// cap at all — `PhotoThumbnailCell`/`CloudThumbTile` each drive their own
// `.task` per visible cell, so a cold open of a PhotoKit or cloud folder
// fired one `PHImageManager.requestImage` / network request per realized
// tile simultaneously.
//
// This mirrors `ThumbnailLoader`'s contract — coalesce-then-gate, with the
// semaphore acquired INSIDE the detached task rather than before
// registering it in `inFlight` — but is built on `BoundedAsyncSemaphore`
// instead of a second hand-rolled waiter list, per the ticket's fix sketch.
// It lives in MapleCore (not the app target) purely so it's testable via
// `swift test` without linking Photos.framework; the PhotoKit specifics stay
// in `ThumbnailProvider`.

import Foundation

public actor ThumbnailFetchGate {
  private struct Producer {
    let id: UUID
    let task: Task<Data?, Never>
  }

  private let semaphore: BoundedAsyncSemaphore
  private var inFlight: [String: Producer] = [:]
  /// Cells awaiting each producer. Cancellation belongs to one cell: a cell
  /// leaving the screen drops only its own entry (#5735).
  private var waiters: [UUID: Set<UUID>] = [:]
  /// Producers whose fetch has started. A started fetch runs to completion
  /// so its result reaches the backend's cache even if every cell left.
  private var running: Set<UUID> = []
  /// Started fetches that gave their permit back because they took too long.
  private var overdue: Set<UUID> = []
  /// The quick stand-in each fetch has shown, and who wants to see it.
  private var standIns: [UUID: Data] = [:]
  private var standInHandlers: [UUID: [UUID: StandInHandler]] = [:]
  private let permitLimit: Duration

  public typealias StandInHandler = @Sendable (Data) async -> Void

  /// A fetch that runs for longer than `permitLimit` lets the next one start.
  public init(maxConcurrent: Int, permitLimit: Duration = .seconds(8)) {
    self.semaphore = BoundedAsyncSemaphore(value: maxConcurrent)
    self.permitLimit = permitLimit
  }

  /// Run `work` for `key`, admitting at most `maxConcurrent` concurrent
  /// fetches across every caller of this gate, and collapsing duplicate
  /// concurrent requests for the same key into one shared result.
  ///
  /// The in-flight check, task registration and waiter registration below
  /// have no `await` between them, so two callers for the same key can
  /// never both start a fetch — the same no-interleaving contract
  /// `ThumbnailLoader.load(for:)` documents for the local path. The
  /// semaphore acquire happens inside the detached task (not here) for the
  /// same reason: an `await` before registration would reopen that race.
  ///
  /// A cancelled caller gives up only its own share and gets `nil` back
  /// once the shared fetch settles. The fetch itself is cancelled only when
  /// no caller is left waiting AND it has not started yet — so a fetch still
  /// queued behind the cap never holds a slot for nobody (jules review,
  /// PR #3159), while one already on the wire finishes for the cells that
  /// remain or for the backend's cache. One that has outlived its permit is
  /// cancelled like a queued one: nothing else bounds how many there are.
  public func fetch(key: String, _ work: @escaping @Sendable () async -> Data?) async -> Data? {
    await fetch(key: key, showStandIn: nil) { _ in await work() }
  }

  /// As above, for a `work` that can offer a stand-in ahead of its result.
  /// Every caller sees it, including one that joins later.
  public func fetch(
    key: String, showStandIn: StandInHandler?,
    _ work: @escaping @Sendable (_ offer: @escaping StandInHandler) async -> Data?
  ) async -> Data? {
    if let existing = inFlight[key] {
      return await wait(on: existing, key: key, showStandIn: showStandIn)
    }

    let id = UUID()
    let sem = semaphore
    let limit = permitLimit
    let task = Task.detached(priority: .utility) { () -> Data? in
      let permit: BoundedAsyncSemaphore.Lease
      do {
        permit = try await sem.lease(limit: limit) { await self.outlivedPermit(id, key: key) }
      } catch {
        // Cancelled while queued behind the cap: no permit to release.
        await self.retire(id, key: key)
        return nil
      }
      guard await self.claimRun(id) else {
        await permit.end()
        await self.retire(id, key: key)
        return nil
      }
      let result = await work { await self.offer($0, from: id) }
      await permit.end()
      await self.retire(id, key: key)
      return result
    }
    let producer = Producer(id: id, task: task)
    inFlight[key] = producer
    return await wait(on: producer, key: key, showStandIn: showStandIn)
  }

  private func offer(_ standIn: Data, from id: UUID) async {
    standIns[id] = standIn
    for handler in standInHandlers[id].map({ Array($0.values) }) ?? [] { await handler(standIn) }
  }

  private func outlivedPermit(_ id: UUID, key: String) {
    guard running.contains(id) else { return }
    overdue.insert(id)
    if waiters[id] == nil, let producer = inFlight[key], producer.id == id {
      abandon(producer, key: key)
    }
  }

  private func abandon(_ producer: Producer, key: String) {
    producer.task.cancel()
    if inFlight[key]?.id == producer.id {
      inFlight.removeValue(forKey: key)
    }
  }

  /// Number of callers currently waiting on `key`'s fetch (test seam).
  func waiterCount(forKey key: String) -> Int {
    inFlight[key].map { waiters[$0.id]?.count ?? 0 } ?? 0
  }

  private func wait(
    on producer: Producer, key: String, showStandIn: StandInHandler?
  ) async -> Data? {
    let waiter = UUID()
    waiters[producer.id, default: []].insert(waiter)
    let shown = standIns[producer.id]
    if let showStandIn, shown == nil {
      standInHandlers[producer.id, default: [:]][waiter] = showStandIn
    }
    return await withTaskCancellationHandler {
      if let showStandIn, let shown { await showStandIn(shown) }
      let result = await producer.task.value
      leave(producer, key: key, waiter: waiter, cancelled: false)
      return Task.isCancelled ? nil : result
    } onCancel: {
      Task { await self.leave(producer, key: key, waiter: waiter, cancelled: true) }
    }
  }

  /// Marks `id` started, unless every caller already left — the actor
  /// serializes this against `leave`, so a fetch is either running (and
  /// kept) or abandoned before `work` begins, never cancelled mid-flight.
  private func claimRun(_ id: UUID) -> Bool {
    guard waiters[id]?.isEmpty == false, !Task.isCancelled else { return false }
    running.insert(id)
    return true
  }

  private func leave(_ producer: Producer, key: String, waiter: UUID, cancelled: Bool) {
    guard waiters[producer.id]?.remove(waiter) != nil else { return }
    standInHandlers[producer.id]?[waiter] = nil
    guard waiters[producer.id]?.isEmpty == true else { return }
    waiters.removeValue(forKey: producer.id)
    let isWorthFinishing = running.contains(producer.id) && !overdue.contains(producer.id)
    guard cancelled, !isWorthFinishing else { return }
    abandon(producer, key: key)
  }

  /// Conditional removal: a newer producer may already own `key` (the last
  /// waiter abandoned this one before it started), and evicting it would
  /// drop that producer's coalescing entry out from under it.
  private func retire(_ id: UUID, key: String) {
    running.remove(id)
    overdue.remove(id)
    standIns[id] = nil
    standInHandlers[id] = nil
    if inFlight[key]?.id == id {
      inFlight.removeValue(forKey: key)
    }
  }
}
