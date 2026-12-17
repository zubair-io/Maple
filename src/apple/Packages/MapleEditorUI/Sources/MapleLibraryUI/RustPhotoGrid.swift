// RustPhotoGrid.swift — Browse's photo grid drawn by the shared Rust surface
// (#6600 Mac, #6604 iPhone/iPad; epic #6556), behind Settings → General →
// "Rust grid (experimental)".
//
// The Rust side owns layout, selection, what to load next, the tile atlas and
// drawing. `RustGridFeeder` keeps it fed with tiles from the same
// ThumbnailProvider the SwiftUI grid uses; each platform's host view owns the
// CAMetalLayer, scrolling and input. First cut: no badges, folder tiles,
// context menus, drag, multi-select or accessibility per tile — the SwiftUI
// grid stays the default for those.

import MapleCanvasUI
import MapleLibrary
import MapleRender
import QuartzCore
import os

private let rustGridLogger = Logger(subsystem: "app.justmaple.aperture", category: "rust-grid")

public enum RustGridPreference {
  public static let defaultsKey = "rustGridExperimental"
}

/// Owns the Rust grid and the asset list it shows, and decodes the tiles it
/// asks for. One per host view.
@MainActor
final class RustGridFeeder {
  private let provider: ThumbnailProvider
  private(set) var grid: RustGridSurface?
  private(set) var assets: [AssetRef] = []
  private var source: (any ImageSource)?
  private var generation = 0
  private var stats = RustGridTimings()

  init(provider: ThumbnailProvider) {
    self.provider = provider
  }

  /// Opens the grid on `layer` the first time a host is on screen.
  func attach(to layer: CAMetalLayer, screenSize: CGSize) {
    guard grid == nil else { return }
    layer.colorspace = CGColorSpace(name: CGColorSpace.sRGB)
    layer.isOpaque = true
    grid = RustGridSurface(layer: layer, screenSize: screenSize)
    grid?.setCount(assets.count)
  }

  func teardown() {
    generation += 1
    grid = nil
  }

  /// Returns whether the list changed, which starts the grid over.
  @discardableResult
  func show(_ newAssets: [AssetRef], source newSource: (any ImageSource)?) -> Bool {
    source = newSource
    guard newAssets.map(\.id) != assets.map(\.id) else { return false }
    assets = newAssets
    generation += 1
    stats = RustGridTimings()
    grid?.setCount(newAssets.count)
    return true
  }

  func asset(at index: Int?) -> AssetRef? {
    index.flatMap { assets.indices.contains($0) ? assets[$0] : nil }
  }

  /// Starts every tile the grid wants and draws if anything changed.
  func tick() {
    guard let grid else { return }
    while let index = grid.nextRequest() {
      guard let asset = asset(at: index) else {
        grid.fail(index)
        continue
      }
      load(index, asset: asset, side: grid.cell, generation: generation)
    }
    let start = CACurrentMediaTime()
    if grid.render() {
      stats.frame(CACurrentMediaTime() - start)
    }
  }

  private func load(_ index: Int, asset: AssetRef, side: Int, generation: Int) {
    let thumbnailSource = PhotoGridItem(local: asset, source: source, overlays: .init())
      .thumbnailSource
    let provider = provider
    let requested = CACurrentMediaTime()
    Task { @MainActor [weak self] in
      let rgba = await ThumbnailRetry.load(
        // Bounded: an unfinished request holds one of the grid's in-flight
        // slots, and a network source's schedule never ends on its own.
        delays: ThumbnailRetry.schedule(for: thumbnailSource).prefix(4),
        sleep: { [weak self] delay in
          try await Task.sleep(for: delay)
          guard let self, generation == self.generation else { throw CancellationError() }
        }
      ) { () async -> [UInt8]? in
        let data = await provider.thumbnail(for: thumbnailSource)
        return await Task.detached(priority: .userInitiated) { () -> [UInt8]? in
          guard let data, let image = ThumbnailDecoder.decodeSync(data) else { return nil }
          return RustGridSurface.tile(from: image, side: side)
        }.value
      }
      guard let self, let grid = self.grid, generation == self.generation else { return }
      guard let rgba else {
        grid.fail(index)
        return
      }
      grid.deliver(index, rgba: rgba)
      self.stats.tile(CACurrentMediaTime() - requested)
    }
  }
}

#if os(macOS)
  import AppKit
  import SwiftUI

  struct RustPhotoGrid: NSViewRepresentable {
    let assets: [AssetRef]
    let source: (any ImageSource)?
    let provider: ThumbnailProvider
    let onSelect: (AssetRef) -> Void
    let onOpen: (AssetRef) -> Void

    func makeNSView(context: Context) -> RustGridHostView {
      RustGridHostView(feeder: RustGridFeeder(provider: provider))
    }

    func updateNSView(_ view: RustGridHostView, context: Context) {
      view.onSelect = onSelect
      view.onOpen = onOpen
      view.show(assets, source: source)
    }

    static func dismantleNSView(_ view: RustGridHostView, coordinator: ()) {
      view.teardown()
    }
  }

  final class RustGridHostView: NSView {
    private let feeder: RustGridFeeder
    private let metalLayer = CAMetalLayer()
    private var displayLink: CADisplayLink?
    private var selected: Int?
    var onSelect: (AssetRef) -> Void = { _ in }
    var onOpen: (AssetRef) -> Void = { _ in }

    init(feeder: RustGridFeeder) {
      self.feeder = feeder
      super.init(frame: .zero)
      wantsLayer = true
      setAccessibilityIdentifier("browse-rust-grid")
      setAccessibilityElement(true)
      setAccessibilityRole(.group)
      setAccessibilityLabel("Photo grid")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    override func makeBackingLayer() -> CALayer { metalLayer }
    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override var wantsUpdateLayer: Bool { true }

    override func viewDidMoveToWindow() {
      super.viewDidMoveToWindow()
      displayLink?.invalidate()
      displayLink = nil
      guard window != nil else { return }
      let screens = NSScreen.screens.map(\.frame.size)
      feeder.attach(
        to: metalLayer,
        screenSize: CGSize(
          width: screens.map(\.width).max() ?? 2560, height: screens.map(\.height).max() ?? 1600))
      relayout()
      let link = displayLink(target: self, selector: #selector(tick))
      link.add(to: .main, forMode: .common)
      displayLink = link
    }

    override func viewDidChangeBackingProperties() {
      super.viewDidChangeBackingProperties()
      relayout()
    }

    override func layout() {
      super.layout()
      relayout()
    }

    private func relayout() {
      guard let grid = feeder.grid, bounds.width > 0, bounds.height > 0 else { return }
      let scale = window?.backingScaleFactor ?? 2
      metalLayer.contentsScale = scale
      grid.resize(bounds.size, scale: scale)
    }

    func teardown() {
      displayLink?.invalidate()
      displayLink = nil
      feeder.teardown()
    }

    func show(_ assets: [AssetRef], source: (any ImageSource)?) {
      if feeder.show(assets, source: source) { selected = nil }
    }

    @objc private func tick(_ link: CADisplayLink) {
      feeder.tick()
    }

    // MARK: Input

    override func scrollWheel(with event: NSEvent) {
      guard let grid = feeder.grid else { return }
      let lines: CGFloat = event.hasPreciseScrollingDeltas ? 1 : 16
      grid.scroll -= event.scrollingDeltaY * lines
    }

    override func mouseDown(with event: NSEvent) {
      window?.makeFirstResponder(self)
      guard let grid = feeder.grid else { return }
      let point = convert(event.locationInWindow, from: nil)
      // A click between tiles clears the Rust selection; keep Return in step.
      selected = grid.click(at: point).flatMap { feeder.asset(at: $0) == nil ? nil : $0 }
      guard let asset = feeder.asset(at: selected) else { return }
      if event.clickCount >= 2 {
        onOpen(asset)
      } else {
        onSelect(asset)
      }
    }

    override func keyDown(with event: NSEvent) {
      guard let grid = feeder.grid else { return super.keyDown(with: event) }
      let step: (columns: Int, rows: Int)? =
        switch event.specialKey {
        case .leftArrow?: (-1, 0)
        case .rightArrow?: (1, 0)
        case .upArrow?: (0, -1)
        case .downArrow?: (0, 1)
        default: nil
        }
      if let step {
        let index = grid.moveSelection(columns: step.columns, rows: step.rows)
        guard let asset = feeder.asset(at: index) else { return }
        selected = index
        onSelect(asset)
        return
      }
      if event.specialKey == .carriageReturn || event.specialKey == .enter,
        let asset = feeder.asset(at: selected)
      {
        onOpen(asset)
        return
      }
      super.keyDown(with: event)
    }
  }
#endif

/// Frame and tile times, logged every so often while the grid is used.
private struct RustGridTimings {
  private var frames: [Double] = []
  private var tiles: [Double] = []

  mutating func frame(_ seconds: Double) {
    frames.append(seconds * 1000)
    guard frames.count >= 240 else { return }
    let summary = Self.summary(frames)
    rustGridLogger.notice("rust grid frames: \(summary, privacy: .public)")
    frames.removeAll(keepingCapacity: true)
  }

  mutating func tile(_ seconds: Double) {
    tiles.append(seconds * 1000)
    guard tiles.count >= 100 else { return }
    let summary = Self.summary(tiles)
    rustGridLogger.notice("rust grid tiles: \(summary, privacy: .public)")
    tiles.removeAll(keepingCapacity: true)
  }

  private static func summary(_ values: [Double]) -> String {
    let sorted = values.sorted()
    let percentile = { (fraction: Double) in
      sorted[min(sorted.count - 1, Int(Double(sorted.count) * fraction))]
    }
    return String(
      format: "n=%d p50=%.2fms p95=%.2fms max=%.2fms", sorted.count, percentile(0.5),
      percentile(0.95), sorted.last ?? 0)
  }
}
