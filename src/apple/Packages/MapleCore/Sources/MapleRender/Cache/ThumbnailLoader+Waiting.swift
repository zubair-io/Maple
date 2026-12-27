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
      await self.endActiveProducer(producerID, key: key)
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
    try await takeSlot(for: id, gate: gate, priority: slotPriority, rankKey: rankKey)
    activeProducers.insert(id)
  }

  /// Past `slotLimit` the slot goes to the next photo: a read that never
  /// returns must not stop the ones queued behind it.
  func takeSlot(
    for id: UUID, gate: ProducerGate, priority: BoundedAsyncSemaphore.Priority,
    rankKey: String? = nil
  ) async throws {
    let slot = try await slots(for: gate).lease(
      priority: priority, rankKey: rankKey, limit: slotLimit,
      onExpiry: { [weak self] in await self?.slotExpired(of: id) })
    guard !Task.isCancelled else {
      await slot.end()
      throw CancellationError()
    }
    heldSlots[id] = slot
  }

  func giveBackSlot(_ id: UUID) async {
    await heldSlots.removeValue(forKey: id)?.end()
  }

  private func slotExpired(of id: UUID) {
    if heldSlots[id]?.isOver == true { heldSlots[id] = nil }
    markOverdue(id)
  }

  /// `id` has taken longer than its work should.
  func markOverdue(_ id: UUID) {
    guard let task = taskProducerIDs.first(where: { $0.value == id })?.key else { return }
    overdueProducers.insert(id)
    if thumbnailWaiters[task] == nil { giveUp(task, id) }
  }

  private func giveUp(_ task: Task<Data?, Never>, _ id: UUID) {
    stopJoining(id)
    task.cancel()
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
    overdueProducers.remove(id)
    if let task = inFlight[key], taskProducerIDs[task] == id {
      inFlight.removeValue(forKey: key)
    }
    taskProducerIDs = taskProducerIDs.filter { $0.value != id }
  }

  private func endActiveProducer(_ id: UUID, key: String) async {
    cleanupLocalProducer(id, key: key)
    await giveBackSlot(id)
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
      guard !overdueProducers.contains(producer) else { return giveUp(task, producer) }
      abandonedProducers.insert(producer)
    }
  }

}
