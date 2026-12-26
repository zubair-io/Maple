import Foundation

extension DJIDroneSession {
  public var isScanning: Bool {
    phase == .browsing && !contents.isRead && !contents.isPaused && contents.failure == nil
  }

  public func open(_ storage: Storage) {
    guard storage != self.storage, phase == .browsing else { return }
    pauseDiscovery()
    read[self.storage] = contents
    self.storage = storage
    contents = read[storage] ?? Contents()
    contents.failure = nil
    discover()
  }

  /// Leaves the search where it is; `tryAgain` goes on from there.
  public func stopReading() {
    guard isScanning else { return }
    contents.isPaused = true
    pauseDiscovery()
    listSelectedPanoramas()
  }

  public func tryAgain() {
    contents.failure = nil
    contents.isPaused = false
    if contents.photoProblem != nil {
      contents.listReport = nil
      contents.hasReadPhotos = false
      contents.hasReadEveryFile = false
    }
    discover()
  }

  func pauseDiscovery() {
    discovering?.cancel()
    discovering = nil
    for task in listing.values { task.cancel() }
    listing = [:]
  }

  func discover() {
    pauseDiscovery()
    listSelectedPanoramas()
    guard !contents.isPaused, !contents.isRead else { return }
    if contents.photoProblem != nil { contents.listReport = nil }
    contents.isReadingEveryFile = false
    let storage = storage
    let list = environment.list
    let identity = identity
    let found = library.discover(storage: storage.rawValue, from: contents.scan) {
      try await list.files(storage: storage.rawValue, mode: .album, identity: identity)
    } everyFile: { [weak self] in
      try Task.checkCancellation()
      self?.contents.isReadingEveryFile = true
      return try await list.files(storage: storage.rawValue, mode: .everyFile, identity: identity)
    }
    discovering = Task {
      do {
        for try await event in found {
          guard !Task.isCancelled else { return }
          take(event)
        }
      } catch {
        guard !Task.isCancelled else { return }
        if error as? DJIFailure == .connectionLost {
          endConnection()
          phase = .lost(error.localizedDescription)
        } else {
          contents.failure = error.localizedDescription
        }
      }
    }
  }

  private func take(_ event: DJIDiscovery) {
    switch event {
    case .photos(let photos, let report):
      contents.hasReadPhotos = true
      contents.hasWholeAlbum = report.isWhole
      keep(report)
      add(photos)
    case .everyFile(let files, let report):
      contents.hasReadEveryFile = true
      contents.isReadingEveryFile = false
      keep(report)
      add(files)
    case .photosUnavailable(let report):
      // No second list follows, and what an earlier try gave stays.
      contents.hasReadEveryFile = true
      keep(report)
    case .panorama(let panorama): add([panorama])
    case .progress(let progress): contents.scan = progress
    }
  }

  private func keep(_ report: DJIListReport) {
    contents.listReport = report
    report.keep(in: environment.ledgerFolder)
  }

  private func add(_ found: [DJIImportItem]) {
    let known = Dictionary(contents.items.map { ($0.id, $0) }) { $1 }
    let grouped = contents.items.reduce(into: Set<DJIImportItem.ID>()) { $0.formUnion($1.shotIDs) }
    let better = found.filter { item in
      guard let known = known[item.id] else { return !grouped.contains(item.id) }
      return !known.hasFinishedPicture && item.hasFinishedPicture
        || known.shots ?? 0 < item.shots ?? 0
    }
    for item in better where !selection.isDisjoint(with: item.shotIDs) {
      selection.subtract(item.shotIDs)
      if standing(of: item) != .imported { selection.insert(item.id) }
    }
    let replaced = better.reduce(into: Set(better.map(\.id))) { $0.formUnion($1.shotIDs) }
    for id in replaced { sources[id] = nil }
    measureParts(of: better)
    contents.items = Self.newestFirst(
      contents.items.filter { !replaced.contains($0.id) } + better)
  }

  static func newestFirst(_ items: [DJIImportItem]) -> [DJIImportItem] {
    items.sorted {
      ($0.captured ?? .distantPast, $0.name) > ($1.captured ?? .distantPast, $1.name)
    }
  }

  /// How much of an unfinished video is here.
  public func bytesHeld(of item: DJIImportItem) -> Int64 { heldVideos[item.id] ?? 0 }

  /// Asked of the disk only when it can have changed, as each tile shows it.
  func measureParts(of items: [DJIImportItem]) {
    for item in items where item.isVideo {
      let bytes = item.cover.map { parts.bytesHeld(of: $0, in: item) } ?? 0
      heldVideos[item.id] = bytes > 0 ? bytes : nil
    }
  }

  public func standing(of item: DJIImportItem) -> Standing {
    if bytesHeld(of: item) > 0 { return .unfinished }
    guard let entry = ledger.items[item.ledgerKey] else {
      return standingOfShots(in: item)
    }
    if entry.isComplete, entry.holdsAll(of: item) { return .imported }
    return entry.files.isEmpty && !entry.isComplete ? .new : .unfinished
  }

  /// The pictures of a shoot may have been imported one by one.
  private func standingOfShots(in item: DJIImportItem) -> Standing {
    guard case .series(let series) = item.kind else { return .new }
    let here = series.photos.count { photo in
      let single = DJIImportItem(kind: .photo(photo), captured: photo.named)
      return ledger.items[single.ledgerKey]?.isComplete == true
    }
    return here == series.photos.count ? .imported : here > 0 ? .unfinished : .new
  }

  /// JPEG data of the camera's own preview; nil when there is none to show.
  public func thumbnail(for item: DJIImportItem) async -> Data? {
    if let known = await thumbnails.known(item) { return known }
    for wait in Self.pictureWaits {
      do {
        try await Task.sleep(for: wait)
        guard phase == .browsing else { return nil }
        return try await thumbnails.thumbnail(for: item)
      } catch { if Task.isCancelled { return nil } }
    }
    return nil
  }

  /// How long to wait before each try at a picture.
  private static let pictureWaits: [Duration] = [.zero, .seconds(1), .seconds(4)]

  // MARK: Choosing

  public func toggle(_ item: DJIImportItem) {
    setChosen([item], to: !selection.contains(item.id))
  }

  /// Already imported pictures are left out.
  public func setChosen(_ items: [DJIImportItem], to isChosen: Bool) {
    if isChosen {
      selection.formUnion(items.filter { standing(of: $0) != .imported }.map(\.id))
    } else {
      selection.subtract(items.map(\.id))
    }
    listSelectedPanoramas()
  }

  /// Where a chosen picture may belong to a shoot whose others the drone has not
  /// named yet. Copied now, it would pass for a photo of its own.
  public var storageWithUnreadPhotos: Storage? {
    var all = read
    all[storage] = contents
    return Storage.allCases.first { place in
      guard let contents = all[place], !contents.hasReadEveryFile else { return false }
      return contents.items.contains { $0.isPhoto && selection.contains($0.id) }
    }
  }

  public var chosen: [DJIImportItem] { allItems.filter { selection.contains($0.id) } }

  var allItems: [DJIImportItem] {
    var all = read
    all[storage] = contents
    return Storage.allCases.flatMap { all[$0]?.items ?? [] }
  }

  /// The size of what is chosen, and how many panoramas are still being
  /// measured and so are not in it.
  public var chosenSize: (bytes: Int64, unmeasured: Int) { chosenSize(besides: DJIOriginalsHere()) }

  /// The same, without what an earlier attempt already copied.
  public func chosenSize(besides here: DJIOriginalsHere) -> (bytes: Int64, unmeasured: Int) {
    chosen.reduce(into: (0, 0)) { total, item in
      if let sources = sources[item.id] ?? item.listedSources {
        total.0 += here.bytesMissing(of: item, sources: sources)
      } else {
        total.1 += 1
      }
    }
  }

  /// A panorama's originals are counted when it is chosen, so its size is
  /// known before the copy starts.
  private func listSelectedPanoramas() {
    guard phase == .browsing else { return }
    for item in chosen where sources[item.id] == nil && listing[item.id] == nil {
      guard case .panorama(let folder) = item.kind else { continue }
      listing[item.id] = Task {
        let found = try? await library.sources(in: folder)
        guard !Task.isCancelled else { return }
        listing[item.id] = nil
        if let found { sources[item.id] = found }
      }
    }
  }
}
