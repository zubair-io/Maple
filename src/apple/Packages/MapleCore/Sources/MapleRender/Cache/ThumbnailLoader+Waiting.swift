import Foundation

// Coalesced thumbnail consumers share a producer but own their cancellation.
extension ThumbnailLoader {
  func awaitThumbnail(_ task: Task<Data?, Never>) async -> Data? {
    let waiter = UUID()
    thumbnailWaiters[task, default: []].insert(waiter)
    if let producer = taskProducerIDs[task] { abandonedProducers.remove(producer) }
    return await withTaskCancellationHandler {
      let result = await task.value
      finishWaiting(task, waiter: waiter, cancelled: false)
      return Task.isCancelled ? nil : result
    } onCancel: {
      Task { await self.finishWaiting(task, waiter: waiter, cancelled: true) }
    }
  }

  /// `before` waits for what `operation` reads, without a slot, and is
  /// cancelled once nobody waits for the thumbnail.
  func startLocalProducer(
    key: String,
    gate: ProducerGate = .decode,
    slotPriority: BoundedAsyncSemaphore.Priority = .standard,
    rankKey: String? = nil,
    before: (@Sendable () async throws -> Void)? = nil,
    operation: @escaping @Sendable () async -> Data?
  ) -> Task<Data?, Never> {
    let producerID = UUID()
    let task = Task.detached(priority: .utility) { () -> Data? in
      do {
        try await before?()
        try await self.beginActiveProducer(
          producerID, gate: gate, slotPriority: slotPriority, rankKey: rankKey)
      } catch {
        await self.cleanupLocalProducer(producerID, key: key)
        return nil
      }
      let result = await Self.$producerID.withValue(producerID) {
        await Self.$producerGate.withValue(gate) { await operation() }
      }
      await self.endActiveProducer(producerID, key: key, gate: gate)
      return result
    }
    taskProducerIDs[task] = producerID
    inFlight[key] = task
    return task
  }

  /// Serialized against `finishWaiting` by the actor: a producer is either
  /// marked active (and kept) or abandoned before its work begins.
  private func beginActiveProducer(
    _ id: UUID, gate: ProducerGate, slotPriority: BoundedAsyncSemaphore.Priority,
    rankKey: String?
  ) async throws {
    try await slots(for: gate).acquire(priority: slotPriority, rankKey: rankKey)
    guard !Task.isCancelled else {
      await slots(for: gate).release()
      throw CancellationError()
    }
    activeProducers.insert(id)
    limitSlot(of: id, gate: gate)
  }

  /// Takes the slot back from a producer that still has it after `slotLimit`:
  /// a read that never returns must not stop the photos queued behind it.
  func limitSlot(of id: UUID, gate: ProducerGate) {
    let limit = slotLimit
    Task.detached(priority: .utility) { [weak self] in
      try? await Task.sleep(for: limit)
      await self?.expireSlot(of: id, gate: gate)
    }
  }

  private func expireSlot(of id: UUID, gate: ProducerGate) async {
    guard activeProducers.contains(id) else { return }
    await giveBackSlot(id, gate: gate)
  }

  /// Number of callers currently waiting on `key`'s producer: whether a
  /// running producer's expensive fallback is still wanted.
  func waiterCount(forKey key: String) -> Int {
    inFlight[key].map { thumbnailWaiters[$0]?.count ?? 0 } ?? 0
  }

  // A producer that has given up must not be joined: a newcomer starts afresh.
  func stopJoining(_ id: UUID) {
    for (key, task) in inFlight where taskProducerIDs[task] == id {
      inFlight.removeValue(forKey: key)
    }
  }

  func setProducerActive(_ id: UUID, _ isActive: Bool) {
    if isActive { activeProducers.insert(id) } else { activeProducers.remove(id) }
  }

  private func cleanupLocalProducer(_ id: UUID, key: String) {
    activeProducers.remove(id)
    abandonedProducers.remove(id)
    slotlessProducers.remove(id)
    if let task = inFlight[key], taskProducerIDs[task] == id {
      inFlight.removeValue(forKey: key)
    }
    taskProducerIDs = taskProducerIDs.filter { $0.value != id }
  }

  private func endActiveProducer(_ id: UUID, key: String, gate: ProducerGate) async {
    let holdsSlot = !slotlessProducers.contains(id)
    cleanupLocalProducer(id, key: key)
    if holdsSlot { await slots(for: gate).release() }
  }

  private func isProducerActive(_ task: Task<Data?, Never>) -> Bool {
    guard let id = taskProducerIDs[task] else { return false }
    return activeProducers.contains(id)
  }

  private func finishWaiting(_ task: Task<Data?, Never>, waiter: UUID, cancelled: Bool) {
    guard thumbnailWaiters[task]?.remove(waiter) != nil else { return }
    guard thumbnailWaiters[task]?.isEmpty == true else { return }
    thumbnailWaiters.removeValue(forKey: task)
    guard cancelled else { return }
    if !isProducerActive(task) {
      task.cancel()
    } else if let producer = taskProducerIDs[task] {
      abandonedProducers.insert(producer)
    }
  }

}
