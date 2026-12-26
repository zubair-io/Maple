import Foundation

extension DJIDroneSession {
  public func room(at folder: URL) -> DJIRoom {
    let waiting = environment.partsFolder.deletingLastPathComponent()
    return DJIRoom(
      folder: environment.freeBytes(folder), parts: environment.freeBytes(waiting),
      isOneDisk: Self.disk(of: folder).map { $0.isEqual(Self.disk(of: waiting)) } ?? false)
  }

  private static func disk(of folder: URL) -> (any NSObjectProtocol)? {
    try? folder.resourceValues(forKeys: [.volumeIdentifierKey]).volumeIdentifier
  }

  /// What copying the chosen takes when `room` has less; nil when it fits.
  public func shortage(in room: DJIRoom, besides here: DJIOriginalsHere) -> Int64? {
    let measured = chosen.compactMap { item in
      (sources[item.id] ?? item.listedSources).map { (item, $0) }
    }
    return room.shortage(for: measured, besides: here)
  }

  public func originalsHere(in folder: URL) -> DJIOriginalsHere {
    var here = ledger.originalsHere(in: folder)
    here.parts = parts
    return here
  }

  /// Copies what is chosen into a folder. The caller keeps access to it until
  /// the task ends, which is when the copy is done or has stopped.
  @discardableResult
  public func importChosen(into folder: URL) -> Task<Void, Never>? {
    let items = chosen
    guard phase == .browsing, !items.isEmpty, storageWithUnreadPhotos == nil else { return nil }
    result = Result()
    itemsToCopy = Self.newestFirst(items)
    copying = Copying(items: items.map(\.id))
    return copy(items, into: folder) {
      // A list that failed closed its connection.
      if !self.environment.list.isOpen { _ = try await self.openList(tries: 1) }
    }
  }

  /// How many of what was chosen an ended import left on the drone.
  public var leftToCopy: Int { itemsToCopy.count { !copying.finished.contains($0.id) } }

  /// Goes on with an import that ended early, on the drone's Wi-Fi again. Whole
  /// files already in the folder stay.
  @discardableResult
  public func carryOn(into folder: URL) -> Task<Void, Never>? {
    let left = allItems.filter { item in
      itemsToCopy.contains { $0.id == item.id } && !copying.finished.contains(item.id)
    }
    // What the last try ended in goes last, or it could hold up all the others
    // each time.
    let isLate = { [copying] (item: DJIImportItem) in
      item.id == copying.current || copying.skipped.contains(item.id)
    }
    let items =
      phase == .stopped(.byReader) || phase == .stopped(.leftMaple)
      ? left : left.filter { !isLate($0) } + left.filter(isLate)
    switch phase {
    case .stopped, .done: break
    default: return nil
    }
    guard !items.isEmpty else { return nil }
    return copy(items, into: folder) {
      try await self.rejoin()
      try await self.reachFiles()
    }
  }

  public func stopImport() { stopImport(.byReader) }

  public var isImporting: Bool { importing != nil }

  private func stopImport(_ reason: Stop) {
    guard importing != nil else { return }
    stopReason = stopReason ?? reason
    importing?.cancel()
  }

  public func keepWhatIsHere() {
    guard case .stopped = phase else { return }
    phase = .done
  }

  private func copy(
    _ items: [DJIImportItem], into folder: URL,
    after connect: @escaping @MainActor () async throws -> Void
  ) -> Task<Void, Never> {
    pauseDiscovery()
    stopReason = nil
    environment.http.forgetFailure()
    phase = .copying
    environment.wakefulness.begin { [weak self] in self?.stopImport(.leftMaple) }
    let store = store
    let task = Task {
      let start = ContinuousClock.now
      var isConnected = false
      do {
        try await connect()
        // The list's connection stays open: it is how the drone knows that
        // this device is still there.
        isConnected = true
        phase = .copying
        let held = copying.finished.flatMap { sources(of: $0) }
        copying.skipped = []
        copying.copiedFiles = held.count
        copying.copiedBytes = held.reduce(0) { $0 + $1.bytes }
        await readPictures(of: items)
        try Task.checkCancellation()
        try await run(try await plans(for: items), into: folder, store: store)
        copying.current = nil
        phase = .done
      } catch {
        let reason = Self.reason(for: error, asked: stopReason, isConnected: isConnected)
        phase = .stopped(reason)
        note(
          error, "ended \(reason.kind)", isConnected: isConnected,
          after: ContinuousClock.now - start)
      }
      importing = nil
      copying.received = 0
      ledger = store.read()
      measureParts(of: allItems)
      selection.subtract(copying.finished)
      environment.wakefulness.end()
      leaveWiFi()
    }
    importing = task
    return task
  }

  /// How many pictures an import waits for before it starts.
  private static let mostPictures = 60

  /// A tile that was never on screen has no picture yet. It is read before the
  /// first file, as the drone is asked for one thing at a time while copying.
  private func readPictures(of items: [DJIImportItem]) async {
    var read = 0
    var failures = 0
    for item in Self.newestFirst(items) where read < Self.mostPictures {
      guard await thumbnails.known(item) == nil else { continue }
      do {
        _ = try await thumbnails.thumbnail(for: item)
        read += 1
        picturesRead += 1
      } catch {
        failures += 1
        if Task.isCancelled || failures == 3 { return }
      }
    }
  }

  private func note(_ error: any Error, _ ending: String, isConnected: Bool, after time: Duration) {
    let facts = [
      ending, isConnected ? "while copying" : "while connecting",
      "\(copying.copiedFiles) files here", "\(copying.received) bytes of the next",
      "after \(Int(time / .seconds(1))) s", environment.http.lastFailure ?? "no network error",
      environment.list.summary, "\((error as NSError).domain) \((error as NSError).code)",
    ]
    importRecord = DJIImportRecord.note(
      facts.joined(separator: ", "), in: environment.ledgerFolder)
  }

  private static func reason(for error: any Error, asked: Stop?, isConnected: Bool) -> Stop {
    if let asked { return asked }
    if !isConnected, canTryAgain(error) { return .unreachable }
    if error as? DJIFailure == .connectionLost { return .wifiDropped }
    return .failed(error.localizedDescription)
  }

  /// A panorama that cannot be read is left out, so it holds up nothing else.
  private func plans(for items: [DJIImportItem]) async throws -> [DJIImportPlan] {
    var lastFailure: DJIFailure?
    for item in items where sources(of: item.id).isEmpty {
      guard case .panorama(let folder) = item.kind else { continue }
      copying.current = item.id
      do { sources[item.id] = try await library.sources(in: folder) } catch let failure
        as DJIFailure where failure != .connectionLost
      {
        lastFailure = failure
        leaveOut(item.id, failure)
      }
    }
    let found = items.filter { !copying.skipped.contains($0.id) }
    if found.isEmpty, let lastFailure { throw lastFailure }
    return found.map { DJIImportPlan(item: $0, sources: sources(of: $0.id)) }
  }

  private func leaveOut(_ id: DJIImportItem.ID, _ failure: DJIFailure) {
    copying.skipped.insert(id)
    importRecord = DJIImportRecord.note(
      "left an item out, \(copying.received) bytes of it came, \(environment.http.lastFailure ?? "no network error"), \(environment.list.summary), \((failure as NSError).code)",
      in: environment.ledgerFolder)
  }

  private func sources(of id: DJIImportItem.ID) -> [DJISource] {
    if let listed = sources[id] { return listed }
    return allItems.first { $0.id == id }?.listedSources ?? []
  }

  private func run(_ plans: [DJIImportPlan], into folder: URL, store: DJILedgerStore) async throws {
    let sizes = plans.flatMap(\.sources).map(\.bytes)
    copying.totalBytes = copying.copiedBytes + sizes.reduce(0, +)
    var here = store.read().originalsHere(in: folder)
    here.parts = parts
    let wanted = plans.map { ($0.item, $0.sources) }
    if let needed = room(at: folder).shortage(for: wanted, besides: here) {
      throw DJIFailure.message(
        "There is not enough room here: this needs \(needed.formatted(.byteCount(style: .file))).")
    }
    enum Event: Sendable {
      case step(DJIImportStep)
      case finished(DJIImportItem.ID, URL, [URL])
      case skipped(DJIImportItem.ID, DJIFailure)
    }
    let (events, sender) = AsyncStream.makeStream(of: Event.self)
    let importer = DJIImporter(http: environment.http, store: store, parts: parts)
    let work = Task {
      defer { sender.finish() }
      try await importer.run(plans, into: folder) {
        sender.yield(.step($0))
      } finished: {
        sender.yield(.finished($0, $1, $2))
      } skipped: {
        sender.yield(.skipped($0, $1))
      }
    }
    let panoramas = Set(plans.filter(\.item.isPanorama).map(\.item.id))
    // A cancelled task stops hearing its stream, so another one listens: a file
    // that lands as the reader stops still counts.
    let listening = Task {
      for await event in events {
        switch event {
        case .step(let step):
          let received = step.isDone ? 0 : step.received
          guard
            step.isDone || step.item != copying.current || step.number != copying.original
              || received - copying.received >= min(step.bytes / 100, 4_000_000)
          else { continue }
          var next = copying
          next.current = step.item
          next.original = step.number
          next.originals = step.count
          next.fileBytes = step.bytes
          next.received = received
          if step.isDone {
            next.copiedFiles += 1
            next.copiedBytes += step.bytes
          }
          copying = next
        case .finished(let id, let folder, let files):
          if let first = files.first, let item = itemsToCopy.first(where: { $0.id == id }) {
            await thumbnails.readCopy(first, of: item)
            picturesRead += 1
          }
          copying.finished.insert(id)
          if panoramas.contains(id) {
            result.panoramas.append(Result.Panorama(folder: folder, originals: files))
          } else {
            result.photos += files
          }
        case .skipped(let id, let failure): leaveOut(id, failure)
        }
      }
    }
    await withTaskCancellationHandler {
      await listening.value
    } onCancel: {
      work.cancel()
    }
    try await work.value
  }
}
