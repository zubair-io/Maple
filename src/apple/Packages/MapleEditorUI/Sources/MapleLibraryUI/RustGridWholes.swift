// RustGridWholes.swift — large, uncropped photos for the Rust grid's largest
// zoom (#6876), where every photo fills the width. The grid asks for the few
// on screen and next to it. The small thumbnail stands in, stretched, until
// the large preview arrives.

import MapleCanvasUI
import MapleLibrary
import MapleRender
import QuartzCore

@MainActor
final class RustGridWholes {
  /// A photo's bytes, about as large as the given number of pixels.
  typealias Fetch = @Sendable (ThumbnailSource, _ side: Int) async -> Data?

  private final class Load {
    /// Nil once nobody wants it.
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

  private enum Event {
    case standIn(RustGridPhoto)
    case sharp(RustGridPhoto)
    case waiting
    case unavailable
  }

  /// How long a load keeps one of the grid's places.
  private static let placeLimit: CFTimeInterval = 1

  private let small: Fetch
  private let large: Fetch
  private var loads: [Int: Load] = [:]
  private var events: [(load: Load, event: Event)] = []

  init(small: @escaping Fetch, large: @escaping Fetch) {
    self.small = small
    self.large = large
  }

  convenience init(provider: ThumbnailProvider) {
    self.init(
      small: { source, _ in await provider.thumbnail(for: source) },
      large: { await provider.preview(for: $0, maxDimension: CGFloat($1)) })
  }

  /// Photos still without their sharp picture.
  var count: Int { loads.count }

  /// The load goes on, further and further apart, for as long as the photo is
  /// wanted.
  func start(_ index: Int, source: ThumbnailSource, side: Int) {
    stop(index)
    let load = Load(index: index)
    loads[index] = load
    let standIn = Task { [weak self, small] in
      guard let photo = await Self.photo(from: small, source, side: side) else { return }
      self?.report(.standIn(photo), for: load)
    }
    load.task = Task { [weak self, large] in
      let photo = await withTaskCancellationHandler {
        await ThumbnailRetry.load(
          delays: ThumbnailRetry.schedule(for: source),
          onEmpty: { _ in self?.report(.waiting, for: load) }
        ) {
          await Self.photo(from: large, source, side: side)
        }
      } onCancel: {
        standIn.cancel()
      }
      guard !Task.isCancelled else { return }
      self?.report(photo.map { .sharp($0) } ?? .unavailable, for: load)
    }
  }

  func stop(_ index: Int) {
    loads.removeValue(forKey: index)?.stop()
  }

  func stopAll() {
    for load in loads.values { load.stop() }
    loads = [:]
    events = []
  }

  /// Hands `grid` what has arrived, at most one photo per frame: each is
  /// several megabytes to copy.
  func apply(to grid: RustGridSurface) {
    let now = CACurrentMediaTime()
    for (index, load) in loads where load.holdsPlace && now - load.started > Self.placeLimit {
      load.holdsPlace = false
      grid.waitWhole(index)
    }
    events.removeAll { $0.load.index == nil }
    guard let (load, event) = events.first, let index = load.index else { return }
    events.removeFirst()
    switch event {
    case .waiting:
      load.holdsPlace = false
      grid.waitWhole(index)
    case .unavailable:
      loads[index] = nil
      grid.failWhole(index)
    case .standIn(let photo):
      show(photo, at: index, isSharp: false, on: grid)
    case .sharp(let photo):
      loads[index] = nil
      show(photo, at: index, isSharp: true, on: grid)
    }
  }

  private func show(
    _ photo: RustGridPhoto, at index: Int, isSharp: Bool, on grid: RustGridSurface
  ) {
    grid.setAspect(index, CGFloat(photo.width) / CGFloat(photo.height))
    grid.deliverWhole(index, photo, isSharp: isSharp)
  }

  private func report(_ event: Event, for load: Load) {
    guard let index = load.index, loads[index] === load else { return }
    // A stand-in that has not been drawn yet is no longer needed.
    if case .sharp = event { events.removeAll { $0.load === load } }
    // Nor is one that comes after the sharp photo.
    let hasSharp = events.contains { waiting in
      if waiting.load === load, case .sharp = waiting.event { true } else { false }
    }
    if !hasSharp { events.append((load, event)) }
  }

  private nonisolated static func photo(
    from fetch: Fetch, _ source: ThumbnailSource, side: Int
  ) async -> RustGridPhoto? {
    guard let data = await fetch(source, side), !Task.isCancelled else { return nil }
    let decoded = try? await PictureDecoding.run { RustGridPhoto(data: data, side: side) }
    return decoded ?? nil
  }
}
