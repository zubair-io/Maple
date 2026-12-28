// RustGridLoads.swift — the thumbnails the Rust grid is waiting for (#6860).
//
// Each tile the grid asks for is one load that lives until its sharp tile
// arrives or the reader scrolls away from it. A load that takes long, or that
// waits to be tried again, gives its place in the grid to the next tile, so a
// few photos that never answer cannot keep the others from loading. Results
// are handed to the grid by `apply`, once per frame and within a time budget,
// so many arriving at once do not cost a scroll its frames.

import CoreGraphics
import MapleCanvasUI
import MapleLibrary
import MapleRender
import QuartzCore
import SwiftUI

@MainActor
final class RustGridLoads {
  /// Loads one thumbnail, after passing on a quick stand-in if it has one.
  typealias Fetch =
    @Sendable (ThumbnailSource, @escaping ThumbnailFetchGate.StandInHandler) async
    -> Data?

  private final class Load {
    /// The tile's index now; nil once nobody wants it.
    var index: Int?
    var task: Task<Void, Never>?
    let started = CACurrentMediaTime()
    var holdsPlace = true

    init(index: Int) { self.index = index }

    func stop() {
      index = nil
      task?.cancel()
    }
  }

  private struct LoadedFile: Sendable {
    let url: URL
    let state: String
  }

  private enum Event {
    case standIn([UInt8])
    case final([UInt8], LoadedFile?)
    case waiting
    case unavailable
  }

  /// How long a load keeps one of the grid's places.
  private static let placeLimit: CFTimeInterval = 1
  /// Time per frame for handing tiles to the GPU.
  private static let budget: CFTimeInterval = 0.002

  private let fetch: Fetch
  private let pause: @Sendable (Duration) async throws -> Void
  private var loads: [Int: Load] = [:]
  private var events: [(load: Load, event: Event)] = []
  /// The files behind finished tiles, as they were when read.
  private var loadedFiles: [Int: LoadedFile] = [:]
  /// Told how long each photo took from being asked for.
  var onTile: (CFTimeInterval) -> Void = { _ in }

  init(
    fetch: @escaping Fetch,
    pause: @escaping @Sendable (Duration) async throws -> Void = {
      try await ThumbnailRetry.pause(for: $0)
    }
  ) {
    self.fetch = fetch
    self.pause = pause
  }

  /// Tiles still without their sharp picture.
  var count: Int { loads.count }
  private(set) var standInsShown = 0

  /// The load goes on, further and further apart, for as long as the tile is
  /// wanted.
  func startPhoto(_ index: Int, source: ThumbnailSource, side: Int) {
    let load = begin(index)
    load.task = Task { [weak self, fetch, pause] in
      var file: LoadedFile?
      let rgba = await ThumbnailRetry.load(
        delays: ThumbnailRetry.schedule(for: source), sleep: pause,
        onEmpty: { count in
          let looksUnavailable = ThumbnailRetry.looksUnavailable(afterEmptyAnswers: count)
          self?.report(looksUnavailable ? .unavailable : .waiting, for: load)
        }
      ) { () async -> [UInt8]? in
        // Before the read, so a change during it is not missed.
        file = await Self.file(of: source)
        let data = await fetch(source) { [weak self] standIn in
          guard let rgba = await Self.tile(from: standIn, side: side) else { return }
          await self?.report(.standIn(rgba), for: load)
        }
        guard !Task.isCancelled, let data else { return nil }
        return await Self.tile(from: data, side: side)
      }
      guard !Task.isCancelled else { return }
      self?.report(rgba.map { .final($0, file) } ?? .unavailable, for: load)
    }
  }

  /// Drawn in its own main-actor task, not in the frame callback.
  func startFolder(_ index: Int, url: URL, side: Int, colorScheme: ColorScheme) {
    let load = begin(index)
    load.task = Task { [weak self] in
      let rgba = await RustGridFolderTile.rgba(for: url, side: side, colorScheme: colorScheme)
      self?.report(rgba.map { .final($0, nil) } ?? .unavailable, for: load)
    }
  }

  func stop(_ index: Int) {
    loadedFiles[index] = nil
    loads.removeValue(forKey: index)?.stop()
  }

  func stopAll() {
    for load in loads.values { load.stop() }
    loads = [:]
    loadedFiles = [:]
    events = []
  }

  /// Follows items to their new places; `previous` is what the grid was given.
  func move(previous: [Int?]) {
    var moved: [Int: Load] = [:]
    for (new, old) in previous.enumerated() {
      guard let old, let load = loads.removeValue(forKey: old) else { continue }
      load.index = new
      moved[new] = load
    }
    for load in loads.values { load.stop() }
    loads = moved
    let files = previous.enumerated().compactMap { new, old in
      old.flatMap { loadedFiles[$0] }.map { (new, $0) }
    }
    loadedFiles = Dictionary(uniqueKeysWithValues: files)
  }

  /// The finished tiles whose photo or edits are no longer what was read.
  func changedSinceLoaded() async -> Set<Int> {
    let files = loadedFiles
    guard let folder = files.values.first?.url else { return [] }
    let changed = try? await FileReads.run(folder, qos: .utility) {
      files.filter { FileState.of($0.value.url) != $0.value.state }.map(\.key)
    }
    return Set(changed ?? [])
  }

  /// Hands `grid` what has arrived, as far as the frame's time allows.
  func apply(to grid: RustGridSurface) {
    let now = CACurrentMediaTime()
    for (index, load) in loads where load.holdsPlace && now - load.started > Self.placeLimit {
      load.holdsPlace = false
      grid.wait(index)
    }
    var applied = 0
    for (load, event) in events {
      applied += 1
      guard let index = load.index else { continue }
      switch event {
      case .waiting:
        load.holdsPlace = false
        grid.wait(index)
      case .unavailable:
        load.holdsPlace = false
        grid.fail(index)
      case .standIn(let rgba):
        if grid.deliverPreview(index, rgba: rgba) { standInsShown += 1 }
        LaunchTimeline.shared.mark(.firstThumbnail)
      case .final(let rgba, let file):
        grid.deliver(index, rgba: rgba)
        loadedFiles[index] = file
        NotificationCenter.default.post(name: .init("MapleTileShown"), object: file?.url.lastPathComponent)
        LaunchTimeline.shared.mark(.firstThumbnail)
        loads[index] = nil
        onTile(CACurrentMediaTime() - load.started)
      }
      if CACurrentMediaTime() - now > Self.budget { break }
    }
    events.removeFirst(applied)
  }

  private func begin(_ index: Int) -> Load {
    stop(index)
    let load = Load(index: index)
    loads[index] = load
    return load
  }

  private func report(_ event: Event, for load: Load) {
    guard load.index != nil else { return }
    // A stand-in that has not been drawn yet is no longer needed.
    if case .final = event { events.removeAll { $0.load === load } }
    events.append((load, event))
  }

  private nonisolated static func file(of source: ThumbnailSource) async -> LoadedFile? {
    guard let url = source.localAssetURL else { return nil }
    return try? await FileReads.run(url) { LoadedFile(url: url, state: FileState.of(url)) }
  }

  private nonisolated static func tile(from data: Data, side: Int) async -> [UInt8]? {
    let decoded = try? await PictureDecoding.run { () -> [UInt8]? in
      guard let image = ThumbnailDecoder.decodeSync(data) else { return nil }
      return RustGridSurface.tile(from: image, side: side)
    }
    return decoded ?? nil
  }
}
