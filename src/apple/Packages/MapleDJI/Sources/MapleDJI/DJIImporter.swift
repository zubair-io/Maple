import Foundation

/// One picture to copy, with the originals it is made of.
struct DJIImportPlan: Sendable {
  let item: DJIImportItem
  let sources: [DJISource]
}

struct DJIImportStep: Sendable {
  let item: DJIImportItem.ID
  /// Counted from 1.
  let number: Int
  let count: Int
  let received: Int64
  let bytes: Int64
  /// The original is checked and in its folder.
  let isDone: Bool
}

/// Copies originals into a folder on this device, one at a time.
actor DJIImporter {
  private let transfer: DJIOriginalTransfer
  private let store: DJILedgerStore
  private let parts: DJIParts
  private let files = FileManager.default

  init(http: any DJIHTTP, store: DJILedgerStore, parts: DJIParts) {
    transfer = DJIOriginalTransfer(http: http)
    self.store = store
    self.parts = parts
  }

  /// Calls back with each item's folder and originals once all of it is here.
  func run(
    _ plans: [DJIImportPlan], into folder: URL,
    step: @escaping @Sendable (DJIImportStep) -> Void,
    finished: @Sendable (DJIImportItem.ID, _ folder: URL, _ files: [URL]) -> Void
  ) async throws {
    try parts.keepOnly(plans)
    var ledger = store.read()
    for plan in plans {
      let key = plan.item.ledgerKey
      var entry = try resumable(ledger.items[key], for: plan, in: folder)
      ledger.items[key] = entry
      try store.write(ledger)
      let home = entry.home(in: folder)
      for (index, source) in plan.sources.enumerated() {
        try Task.checkCancellation()
        let report = { @Sendable (received: Int64, isDone: Bool) in
          step(
            DJIImportStep(
              item: plan.item.id, number: index + 1, count: plan.sources.count,
              received: received, bytes: source.bytes, isDone: isDone))
        }
        report(0, false)
        if entry.files.contains(where: { $0.source == source.name && $0.bytes == source.bytes }) {
          report(source.bytes, true)
          continue
        }
        let receipt: DJIOriginalReceipt
        do {
          receipt = try await fetch(source, of: plan.item) { report($0, false) }
        } catch let failure as DJIFailure where !source.isOriginal && failure != .connectionLost {
          // The drone can leave its own panorama picture broken. The originals
          // are whole without it, and the item stays marked as unfinished.
          djiLog.error("Finished picture: \(failure.localizedDescription, privacy: .public)")
          continue
        }
        let name = try place(receipt, named: source.name, in: home)
        entry.files.append(
          DJILedger.File(
            source: source.name, name: name, bytes: source.bytes, sha256: receipt.sha256))
        ledger.items[key] = entry
        try store.write(ledger)
        report(source.bytes, true)
      }
      entry.isComplete = true
      ledger.items[key] = entry
      try store.write(ledger)
      let originals = entry.files.filter { file in
        plan.sources.contains { $0.name == file.source && $0.isOriginal }
      }
      finished(plan.item.id, home, originals.map { home.appending(path: $0.name) })
    }
  }

  private func fetch(
    _ source: DJISource, of item: DJIImportItem, progress: @escaping @Sendable (Int64) -> Void
  ) async throws -> DJIOriginalReceipt {
    guard source.format.isVideo else {
      return try await transfer.fetch(
        path: source.path, storage: item.storage, format: source.format,
        listedBytes: source.bytes, progress: progress)
    }
    return try await transfer.fetchVideo(
      source, storage: item.storage, partial: parts.url(of: source, in: item), progress: progress)
  }

  /// The earlier attempt at this item, less any file that is not here as it
  /// was written. One made in another folder starts over in this one.
  private func resumable(_ entry: DJILedger.Item?, for plan: DJIImportPlan, in folder: URL) throws
    -> DJILedger.Item
  {
    if var entry {
      let home = entry.home(in: folder)
      entry.files = try entry.files.filter { file in
        let url = home.appending(path: file.name)
        guard files.fileExists(atPath: url.path) else { return false }
        return try DJIOriginalTransfer.sha256(of: url) == file.sha256
      }
      entry.isComplete = false
      if !entry.files.isEmpty || isEmptyFolder(entry, in: folder) { return entry }
    }
    guard plan.item.hasOwnFolder else { return DJILedger.Item() }
    let name = freeName(plan.item.name, in: folder)
    try files.createDirectory(
      at: folder.appending(path: name, directoryHint: .isDirectory),
      withIntermediateDirectories: false)
    return DJILedger.Item(folder: name)
  }

  private func isEmptyFolder(_ entry: DJILedger.Item, in folder: URL) -> Bool {
    guard entry.folder != nil else { return true }
    let held = try? files.contentsOfDirectory(atPath: entry.home(in: folder).path)
    return held?.isEmpty == true
  }

  /// Moves a checked file into the folder under a name nothing else has. It
  /// arrives under a hidden name first, so the folder never shows half of one.
  private func place(_ receipt: DJIOriginalReceipt, named name: String, in folder: URL) throws
    -> String
  {
    // What came of a video is kept until it is in the folder.
    let isVideo = receipt.format.isVideo
    defer { if !isVideo { try? files.removeItem(at: receipt.url) } }
    if try isAlreadyHere(receipt, as: folder.appending(path: name)) {
      try? files.removeItem(at: receipt.url)
      return name
    }
    let part = folder.appending(path: ".\(UUID().uuidString).part")
    do {
      try files.moveItem(at: receipt.url, to: part)
      let free = freeName(name, in: folder)
      try files.moveItem(at: part, to: folder.appending(path: free))
      return free
    } catch {
      if isVideo, !files.fileExists(atPath: receipt.url.path) {
        try? files.moveItem(at: part, to: receipt.url)
      }
      try? files.removeItem(at: part)
      throw error
    }
  }

  /// Maple can be ended after placing a file and before writing it down.
  private func isAlreadyHere(_ receipt: DJIOriginalReceipt, as url: URL) throws -> Bool {
    guard files.fileExists(atPath: url.path) else { return false }
    return try DJIOriginalTransfer.sha256(of: url) == receipt.sha256
  }

  private func freeName(_ name: String, in folder: URL) -> String {
    let url = URL(filePath: name)
    let ending = url.pathExtension.isEmpty ? "" : "." + url.pathExtension
    let stem = url.deletingPathExtension().lastPathComponent
    var candidate = name
    var number = 2
    while files.fileExists(atPath: folder.appending(path: candidate).path) {
      candidate = "\(stem) \(number)\(ending)"
      number += 1
    }
    return candidate
  }
}
