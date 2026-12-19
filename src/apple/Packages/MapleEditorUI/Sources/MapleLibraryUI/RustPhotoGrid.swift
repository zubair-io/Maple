// RustPhotoGrid.swift — Browse's photo grid drawn by the shared Rust surface
// (#6600 Mac, #6604 iPhone/iPad; epic #6556), behind Settings → General →
// "Rust grid (experimental)".
//
// The Rust side owns layout, selection, what to load next, the tile atlas and
// drawing. `RustGridFeeder` keeps it fed with tiles from the same
// ThumbnailProvider the SwiftUI grid uses; each platform's host view owns the
// CAMetalLayer, scrolling and input. Sub-folders come first, as the
// `FolderTile` design the host draws itself (#6628, #6688). First cut: no badges, context menus, drag,
// multi-select or accessibility per tile — the SwiftUI grid stays the
// default for those.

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

/// One tile of the Rust grid: the current folder's sub-folders come first,
/// then its photos.
enum RustGridItem {
  case folder(URL)
  case photo(AssetRef)
}

/// How photo tiles sit in the Rust grid: `columns` fixed across, or nil for
/// the Mac's adaptive columns.
struct RustGridSpacing: Equatable {
  var columns: Int?
  var gap: CGFloat
  var padding: CGFloat
  var radius: CGFloat
}

/// Owns the Rust grid and the folders and photos it shows, and makes the
/// tiles it asks for. One per host view.
@MainActor
final class RustGridFeeder {
  private let provider: ThumbnailProvider
  private(set) var grid: RustGridSurface?
  private var folders: [URL] = []
  private var assets: [AssetRef] = []
  private var spacing: RustGridSpacing?
  private var source: (any ImageSource)?
  var colorScheme: ColorScheme = .dark
  private var selectedID: AssetRef.ID?
  private var revealPending = false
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
    if let spacing { apply(spacing) }
    grid?.setItems(folders: folders.count, photos: assets.count)
    revealPending = true
  }

  /// Lays photos out as `newSpacing` says; nil keeps the adaptive columns.
  func setSpacing(_ newSpacing: RustGridSpacing?) {
    guard newSpacing != spacing, let newSpacing else { return }
    spacing = newSpacing
    apply(newSpacing)
  }

  private func apply(_ spacing: RustGridSpacing) {
    grid?.setSpacing(
      columns: spacing.columns, gap: spacing.gap, padding: spacing.padding,
      radius: spacing.radius)
  }

  func teardown() {
    generation += 1
    grid = nil
  }

  /// Returns whether the folders or photos changed, which starts the grid
  /// over. A new list or a selection made elsewhere (such as the photo a
  /// viewer was showing) is scrolled into view on the next tick.
  @discardableResult
  func show(
    folders newFolders: [URL], photos newAssets: [AssetRef],
    source newSource: (any ImageSource)?, selectedID newSelection: AssetRef.ID?
  ) -> Bool {
    source = newSource
    if newSelection != selectedID {
      selectedID = newSelection
      revealPending = true
    }
    guard newFolders != folders || newAssets.map(\.id) != assets.map(\.id) else { return false }
    folders = newFolders
    assets = newAssets
    generation += 1
    stats = RustGridTimings()
    grid?.setItems(folders: folders.count, photos: assets.count)
    revealPending = true
    return true
  }

  /// The grid's own selection, so a click or tap is not scrolled to again
  /// when it comes back as the selected ID.
  /// A folder or an empty spot leaves the browse selection as it was, so it
  /// is not scrolled back to.
  func noteSelection(_ index: Int?) {
    if let id = asset(at: index)?.id { selectedID = id }
  }

  func item(at index: Int?) -> RustGridItem? {
    guard let index, index >= 0 else { return nil }
    if index < folders.count { return .folder(folders[index]) }
    let photo = index - folders.count
    return assets.indices.contains(photo) ? .photo(assets[photo]) : nil
  }

  func asset(at index: Int?) -> AssetRef? {
    guard case .photo(let asset) = item(at: index) else { return nil }
    return asset
  }

  /// Starts every tile the grid wants and draws if anything changed.
  /// Returns the tile it scrolled into view, if it revealed one.
  @discardableResult
  func tick() -> Int? {
    guard let grid else { return nil }
    let revealed = revealSelection(in: grid)
    while let index = grid.nextRequest() {
      switch item(at: index) {
      case .folder(let url):
        loadFolder(index, url: url, side: grid.cell, generation: generation)
      case .photo(let asset):
        load(index, asset: asset, side: grid.cell, generation: generation)
      case nil:
        grid.fail(index)
      }
    }
    let start = CACurrentMediaTime()
    if grid.render() {
      stats.frame(CACurrentMediaTime() - start)
    }
    return revealed
  }

  private func revealSelection(in grid: RustGridSurface) -> Int? {
    guard revealPending else { return nil }
    revealPending = false
    guard let selectedID, let photo = assets.firstIndex(where: { $0.id == selectedID }) else {
      return nil
    }
    return grid.select(folders.count + photo)
  }

  /// Drawn in its own main-actor task, not in the frame callback, and
  /// handed over later like a thumbnail, so it counts against the grid's
  /// in-flight limit.
  private func loadFolder(_ index: Int, url: URL, side: Int, generation: Int) {
    let colorScheme = colorScheme
    Task { @MainActor [weak self] in
      let rgba = await RustGridFolderTile.rgba(for: url, side: side, colorScheme: colorScheme)
      guard let self, let grid = self.grid, generation == self.generation else { return }
      guard let rgba else {
        grid.fail(index)
        return
      }
      grid.deliver(index, rgba: rgba)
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
    let folders: [URL]
    let assets: [AssetRef]
    let source: (any ImageSource)?
    let selectedID: AssetRef.ID?
    let provider: ThumbnailProvider
    let onSelect: (AssetRef) -> Void
    let onOpen: (AssetRef) -> Void
    let onOpenFolder: (URL) -> Void

    func makeNSView(context: Context) -> RustGridHostView {
      RustGridHostView(feeder: RustGridFeeder(provider: provider))
    }

    func updateNSView(_ view: RustGridHostView, context: Context) {
      view.onSelect = onSelect
      view.onOpen = onOpen
      view.onOpenFolder = onOpenFolder
      view.show(
        folders: folders, photos: assets, source: source, selectedID: selectedID,
        colorScheme: context.environment.colorScheme)
    }

    static func dismantleNSView(_ view: RustGridHostView, coordinator: ()) {
      view.teardown()
    }
  }

  /// The scroller's document: as tall as the grid's content and see-through,
  /// so it only gives the scroller something to scroll. Clicks go to the host.
  private final class RustGridDocumentView: NSView {
    var onMouseDown: (NSEvent) -> Void = { _ in }
    override var isFlipped: Bool { true }
    override func mouseDown(with event: NSEvent) { onMouseDown(event) }
  }

  /// A transparent NSScrollView over the Metal layer supplies the Mac's own
  /// scrolling: eased wheel notches, trackpad momentum and the elastic bounce
  /// at either end. Only its offset reaches the grid, as on iPhone.
  final class RustGridHostView: NSView {
    private let feeder: RustGridFeeder
    private let metalLayer = CAMetalLayer()
    private let scroller = NSScrollView()
    private let document = RustGridDocumentView()
    private var displayLink: CADisplayLink?
    private var selected: Int?
    var onSelect: (AssetRef) -> Void = { _ in }
    var onOpen: (AssetRef) -> Void = { _ in }
    var onOpenFolder: (URL) -> Void = { _ in }

    init(feeder: RustGridFeeder) {
      self.feeder = feeder
      super.init(frame: .zero)
      wantsLayer = true
      scroller.drawsBackground = false
      scroller.hasVerticalScroller = true
      scroller.autohidesScrollers = true
      scroller.verticalScrollElasticity = .allowed
      scroller.documentView = document
      scroller.contentView.postsBoundsChangedNotifications = true
      document.onMouseDown = { [weak self] event in self?.mouseDown(with: event) }
      addSubview(scroller)
      NotificationCenter.default.addObserver(
        self, selector: #selector(scrolled), name: NSView.boundsDidChangeNotification,
        object: scroller.contentView)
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
      scroller.frame = bounds
      guard let grid = feeder.grid, bounds.width > 0, bounds.height > 0 else { return }
      let scale = window?.backingScaleFactor ?? 2
      metalLayer.contentsScale = scale
      grid.resize(bounds.size, scale: scale)
      syncScroller()
    }

    @objc private func scrolled() {
      feeder.grid?.follow(scrollerOffset: scroller.contentView.bounds.origin.y)
    }

    /// Keeps the scroller as tall as the grid and at the grid's offset after
    /// the grid moves itself: a new folder, a resize, or a selection it
    /// scrolled into view. Left alone while a bounce pulls past either end.
    private func syncScroller() {
      guard let grid = feeder.grid else { return }
      let size = NSSize(width: scroller.contentSize.width, height: grid.contentHeight)
      if document.frame.size != size { document.setFrameSize(size) }
      let clip = scroller.contentView
      let offset = clip.bounds.origin.y
      let limit = max(0, size.height - clip.bounds.height)
      guard offset >= 0, offset <= limit, abs(offset - grid.scroll) > 0.5 else { return }
      clip.scroll(to: NSPoint(x: 0, y: grid.scroll))
      scroller.reflectScrolledClipView(clip)
    }

    func teardown() {
      NotificationCenter.default.removeObserver(
        self, name: NSView.boundsDidChangeNotification, object: scroller.contentView)
      displayLink?.invalidate()
      displayLink = nil
      feeder.teardown()
    }

    func show(
      folders: [URL], photos: [AssetRef], source: (any ImageSource)?, selectedID: AssetRef.ID?,
      colorScheme: ColorScheme
    ) {
      feeder.colorScheme = colorScheme
      if feeder.show(folders: folders, photos: photos, source: source, selectedID: selectedID) {
        selected = nil
        syncScroller()
      }
    }

    private func open(_ index: Int?) {
      switch feeder.item(at: index) {
      case .folder(let url): onOpenFolder(url)
      case .photo(let asset): onOpen(asset)
      case nil: break
      }
    }

    @objc private func tick(_ link: CADisplayLink) {
      if let revealed = feeder.tick() { selected = revealed }
      syncScroller()
    }

    // MARK: Input

    override func mouseDown(with event: NSEvent) {
      window?.makeFirstResponder(self)
      guard let grid = feeder.grid else { return }
      let point = convert(event.locationInWindow, from: nil)
      // A click between tiles clears the Rust selection; keep Return in step.
      selected = grid.click(at: point).flatMap { feeder.item(at: $0) == nil ? nil : $0 }
      feeder.noteSelection(selected)
      if event.clickCount >= 2 {
        open(selected)
      } else if let asset = feeder.asset(at: selected) {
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
        guard feeder.item(at: index) != nil else { return }
        selected = index
        feeder.noteSelection(index)
        if let asset = feeder.asset(at: index) { onSelect(asset) }
        return
      }
      if event.specialKey == .carriageReturn || event.specialKey == .enter,
        feeder.item(at: selected) != nil
      {
        open(selected)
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
