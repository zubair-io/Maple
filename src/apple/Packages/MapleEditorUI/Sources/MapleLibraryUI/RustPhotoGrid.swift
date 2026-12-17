// RustPhotoGrid.swift — Browse's photo grid drawn by the shared Rust surface
// (#6600, epic #6556), behind Settings → General → "Rust grid (experimental)".
//
// The Rust side owns layout, selection, what to load next, the tile atlas and
// drawing; this view owns the CAMetalLayer, scrolling, clicks and keys, and
// feeds tiles from the same ThumbnailProvider the SwiftUI grid uses. First
// cut: no badges, folder tiles, context menus, drag, multi-select or
// accessibility per tile — the SwiftUI grid stays the default for those.

#if os(macOS)
  import AppKit
  import MapleCanvasUI
  import MapleLibrary
  import MapleRender
  import QuartzCore
  import SwiftUI
  import os

  private let rustGridLogger = Logger(subsystem: "app.justmaple.aperture", category: "rust-grid")

  public enum RustGridPreference {
    public static let defaultsKey = "rustGridExperimental"
  }

  struct RustPhotoGrid: NSViewRepresentable {
    let assets: [AssetRef]
    let source: (any ImageSource)?
    let provider: ThumbnailProvider
    let onSelect: (AssetRef) -> Void
    let onOpen: (AssetRef) -> Void

    func makeNSView(context: Context) -> RustGridHostView {
      RustGridHostView(provider: provider)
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
    private let provider: ThumbnailProvider
    private let metalLayer = CAMetalLayer()
    private var grid: RustGridSurface?
    private var displayLink: CADisplayLink?
    private var assets: [AssetRef] = []
    private var source: (any ImageSource)?
    private var generation = 0
    private var selected: Int?
    private var stats = RustGridTimings()
    var onSelect: (AssetRef) -> Void = { _ in }
    var onOpen: (AssetRef) -> Void = { _ in }

    init(provider: ThumbnailProvider) {
      self.provider = provider
      super.init(frame: .zero)
      wantsLayer = true
      metalLayer.colorspace = CGColorSpace(name: CGColorSpace.sRGB)
      metalLayer.isOpaque = true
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
      if grid == nil {
        let screens = NSScreen.screens.map(\.frame.size)
        let screen = CGSize(
          width: screens.map(\.width).max() ?? 2560, height: screens.map(\.height).max() ?? 1600)
        grid = RustGridSurface(layer: metalLayer, screenSize: screen)
        grid?.setCount(assets.count)
      }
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
      guard let grid, bounds.width > 0, bounds.height > 0 else { return }
      let scale = window?.backingScaleFactor ?? 2
      metalLayer.contentsScale = scale
      grid.resize(bounds.size, scale: scale)
    }

    func teardown() {
      displayLink?.invalidate()
      displayLink = nil
      generation += 1
      grid = nil
    }

    func show(_ newAssets: [AssetRef], source newSource: (any ImageSource)?) {
      self.source = newSource
      guard newAssets.map(\.id) != assets.map(\.id) else { return }
      assets = newAssets
      generation += 1
      selected = nil
      stats = RustGridTimings()
      grid?.setCount(newAssets.count)
    }

    // MARK: Frames and tiles

    @objc private func tick(_ link: CADisplayLink) {
      guard let grid else { return }
      requestTiles(grid)
      let start = CACurrentMediaTime()
      if grid.render() {
        stats.frame(CACurrentMediaTime() - start)
      }
    }

    private func requestTiles(_ grid: RustGridSurface) {
      while let index = grid.nextRequest() {
        guard assets.indices.contains(index) else {
          grid.fail(index)
          continue
        }
        load(index, asset: assets[index], side: grid.cell, generation: generation)
      }
    }

    private func load(_ index: Int, asset: AssetRef, side: Int, generation: Int) {
      let thumbnailSource = PhotoGridItem(local: asset, source: source, overlays: .init())
        .thumbnailSource
      let provider = provider
      let requested = CACurrentMediaTime()
      Task { @MainActor [weak self] in
        let data = await provider.thumbnail(for: thumbnailSource)
        let rgba = await Task.detached(priority: .userInitiated) { () -> [UInt8]? in
          guard let data, let image = ThumbnailDecoder.decodeSync(data) else { return nil }
          return RustGridSurface.tile(from: image, side: side)
        }.value
        guard let self, let grid = self.grid, generation == self.generation else { return }
        guard let rgba else {
          grid.fail(index)
          return
        }
        grid.deliver(index, rgba: rgba)
        self.stats.tile(CACurrentMediaTime() - requested)
      }
    }

    // MARK: Input

    override func scrollWheel(with event: NSEvent) {
      guard let grid else { return }
      let lines: CGFloat = event.hasPreciseScrollingDeltas ? 1 : 16
      grid.scroll -= event.scrollingDeltaY * lines
    }

    override func mouseDown(with event: NSEvent) {
      window?.makeFirstResponder(self)
      guard let grid else { return }
      let point = convert(event.locationInWindow, from: nil)
      // A click between tiles clears the Rust selection; keep Return in step.
      selected = grid.click(at: point).flatMap { assets.indices.contains($0) ? $0 : nil }
      guard let index = selected else { return }
      if event.clickCount >= 2 {
        onOpen(assets[index])
      } else {
        onSelect(assets[index])
      }
    }

    override func keyDown(with event: NSEvent) {
      guard let grid else { return super.keyDown(with: event) }
      let step: (columns: Int, rows: Int)? =
        switch event.specialKey {
        case .leftArrow?: (-1, 0)
        case .rightArrow?: (1, 0)
        case .upArrow?: (0, -1)
        case .downArrow?: (0, 1)
        default: nil
        }
      if let step {
        guard let index = grid.moveSelection(columns: step.columns, rows: step.rows),
          assets.indices.contains(index)
        else { return }
        selected = index
        onSelect(assets[index])
        return
      }
      if event.specialKey == .carriageReturn || event.specialKey == .enter,
        let selected, assets.indices.contains(selected)
      {
        onOpen(assets[selected])
        return
      }
      super.keyDown(with: event)
    }
  }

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
#endif
