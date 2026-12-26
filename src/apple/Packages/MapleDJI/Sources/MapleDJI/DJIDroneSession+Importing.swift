import Foundation

extension DJIDroneSession {
  public func freeBytes(at folder: URL) -> Int64? { environment.freeBytes(folder) }

  /// Copies what is chosen into a folder the caller keeps access to until
  /// `phase` leaves `copying`.
  public func importChosen(into folder: URL) {
    let items = chosen
    guard phase == .browsing, !items.isEmpty else { return }
    result = Result()
    copying = Copying(items: items.map(\.id))
    copy(items, into: folder) {}
  }

  /// Goes on with a stopped import. Whole files already in the folder stay.
  public func carryOn(into folder: URL) {
    let items = allItems.filter {
      copying.items.contains($0.id) && !copying.finished.contains($0.id)
    }
    guard case .stopped = phase, !items.isEmpty else { return }
    copy(items, into: folder) { try await self.rejoin() }
  }

  public func stopImport() { stopImport(.byReader) }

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
  ) {
    pauseDiscovery()
    environment.list.stop()
    stopReason = nil
    phase = .copying
    let held = copying.finished.flatMap { sources(of: $0) }
    copying.copiedFiles = held.count
    copying.copiedBytes = held.reduce(0) { $0 + $1.bytes }
    environment.wakefulness.begin { [weak self] in self?.stopImport(.leftMaple) }
    let store = store
    importing = Task {
      do {
        try await connect()
        phase = .copying
        try await run(try await plans(for: items), into: folder, store: store)
        phase = .done
      } catch {
        phase = .stopped(Self.reason(for: error, asked: stopReason))
      }
      importing = nil
      copying.current = nil
      copying.received = 0
      ledger = store.read()
      selection.subtract(copying.finished)
      environment.wakefulness.end()
      leaveWiFi()
    }
  }

  private static func reason(for error: any Error, asked: Stop?) -> Stop {
    if let asked { return asked }
    if error as? DJIFailure == .connectionLost { return .wifiDropped }
    return .failed(error.localizedDescription)
  }

  private func plans(for items: [DJIImportItem]) async throws -> [DJIImportPlan] {
    for item in items where sources(of: item.id).isEmpty {
      guard case .panorama(let folder) = item.kind else { continue }
      copying.current = item.id
      sources[item.id] = try await library.sources(in: folder)
    }
    return items.map { DJIImportPlan(item: $0, sources: sources(of: $0.id)) }
  }

  private func sources(of id: DJIImportItem.ID) -> [DJIPanoramaSource] {
    if let listed = sources[id] { return listed }
    guard let item = allItems.first(where: { $0.id == id }), case .photo = item.kind else {
      return []
    }
    return item.cover.map { [$0] } ?? []
  }

  private func run(_ plans: [DJIImportPlan], into folder: URL, store: DJILedgerStore) async throws {
    let sizes = plans.flatMap(\.sources).map(\.bytes)
    let needed = sizes.reduce(0, +)
    copying.totalBytes = copying.copiedBytes + needed
    if let free = environment.freeBytes(folder), free < needed + (sizes.max() ?? 0) {
      throw DJIFailure.message(
        "There is not enough room here: this needs \(needed.formatted(.byteCount(style: .file))).")
    }
    enum Event: Sendable {
      case step(DJIImportStep)
      case finished(DJIImportItem.ID, URL, [URL])
    }
    let (events, sender) = AsyncStream.makeStream(of: Event.self)
    let importer = DJIImporter(http: environment.http, store: store)
    let work = Task {
      defer { sender.finish() }
      try await importer.run(plans, into: folder) {
        sender.yield(.step($0))
      } finished: {
        sender.yield(.finished($0, $1, $2))
      }
    }
    let panoramas = Set(plans.filter(\.item.isPanorama).map(\.item.id))
    var held = copying.copiedFiles
    var heldBytes = copying.copiedBytes
    await withTaskCancellationHandler {
      for await event in events {
        switch event {
        case .step(let step):
          copying.current = step.item
          copying.original = step.number
          copying.originals = step.count
          copying.fileBytes = step.bytes
          if step.isDone {
            held += 1
            heldBytes += step.bytes
          }
          copying.copiedFiles = held
          copying.copiedBytes = heldBytes
          copying.received = step.isDone ? 0 : step.received
        case .finished(let id, let folder, let files):
          copying.finished.insert(id)
          if panoramas.contains(id) {
            result.panoramas.append(Result.Panorama(folder: folder, originals: files))
          } else {
            result.photos += files
          }
        }
      }
    } onCancel: {
      work.cancel()
    }
    try await work.value
  }
}
