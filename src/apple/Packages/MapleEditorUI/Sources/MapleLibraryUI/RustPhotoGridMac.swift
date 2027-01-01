// RustPhotoGridMac.swift — the Mac host for the Rust photo grid (#6600). A
// click selects; a double-click or Return opens the folder or photo.

#if os(macOS)
  import AppKit
  import MapleCanvasUI
  import MapleLibrary
  import MapleRender
  import QuartzCore
  import SwiftUI

  struct RustPhotoGrid: NSViewRepresentable {
    let folders: [URL]
    var folderHoldings: [URL: String] = [:]
    let assets: [AssetRef]
    var spacing: RustGridSpacing? = nil
    var level = RustGridLevel.remembered
    let source: (any ImageSource)?
    let selectedID: AssetRef.ID?
    let provider: ThumbnailProvider
    var header: AnyView? = nil
    let listing: UInt64
    let place: RustGridPlace
    let onSelect: (AssetRef) -> Void
    let onOpen: (AssetRef) -> Void
    let onOpenFolder: (URL) -> Void

    func makeNSView(context: Context) -> RustGridHostView {
      RustGridHostView(feeder: RustGridFeeder(provider: provider), place: place)
    }

    func updateNSView(_ view: RustGridHostView, context: Context) {
      view.onSelect = onSelect
      view.onOpen = onOpen
      view.onOpenFolder = onOpenFolder
      view.showHeader(header, environment: context.environment)
      view.show(
        folders: folders, photos: assets, spacing: spacing, level: level, source: source,
        selectedID: selectedID,
        listing: listing,
        colorScheme: context.environment.colorScheme)
      view.showHoldings(folderHoldings)
    }

    static func dismantleNSView(_ view: RustGridHostView, coordinator: ()) {
      view.teardown()
    }
  }

  /// The scroller's document: as tall as the grid's content and see-through,
  /// so it only gives the scroller something to scroll. Clicks go to the host.
  private final class RustGridDocumentView: NSView {
    var onMouseDown: (NSEvent) -> Void = { _ in }
    var onMagnify: (NSEvent) -> Void = { _ in }
    override var isFlipped: Bool { true }
    override func mouseDown(with event: NSEvent) { onMouseDown(event) }
    override func magnify(with event: NSEvent) { onMagnify(event) }
  }

  /// A transparent NSScrollView over the Metal layer supplies the Mac's own
  /// scrolling: eased wheel notches, trackpad momentum and the elastic bounce
  /// at either end. Only its offset reaches the grid, as on iPhone.
  final class RustGridHostView: NSView {
    private let feeder: RustGridFeeder
    private let metalLayer = CAMetalLayer()
    private let scroller = NSScrollView()
    private let document = RustGridDocumentView()
    private let header = RustGridHeaderHost()
    private let place: RustGridPlace
    private var listing: UInt64?
    private var displayLink: CADisplayLink?
    private var selected: Int?
    var onSelect: (AssetRef) -> Void = { _ in }
    var onOpen: (AssetRef) -> Void = { _ in }
    var onOpenFolder: (URL) -> Void = { _ in }
    /// How far apart the fingers are on the trackpad against the start.
    private var pinchScale: CGFloat = 1

    init(feeder: RustGridFeeder, place: RustGridPlace) {
      self.feeder = feeder
      self.place = place
      super.init(frame: .zero)
      wantsLayer = true
      scroller.drawsBackground = false
      scroller.hasVerticalScroller = true
      scroller.autohidesScrollers = true
      scroller.verticalScrollElasticity = .allowed
      scroller.documentView = document
      scroller.contentView.postsBoundsChangedNotifications = true
      document.onMouseDown = { [weak self] event in self?.mouseDown(with: event) }
      document.onMagnify = { [weak self] event in self?.magnify(with: event) }
      feeder.onMoved = { [weak self] in self?.followGrid() }
      addSubview(scroller)
      header.onResize = { [weak self] old in self?.headerResized(from: old) }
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
      header.setWidth(scroller.contentSize.width)
      grid.setTopInset(header.layout.height)
      syncScroller()
      if let listing, let rest = place.takeRest(listing: listing) {
        feeder.resume(rest)
        scroll(to: rest.offset)
      }
    }

    private var offset: CGFloat { scroller.contentView.bounds.origin.y }

    @objc private func scrolled() {
      feeder.grid?.follow(scrollerOffset: header.layout.gridOffset(at: offset))
    }

    private func scroll(to newOffset: CGFloat) {
      let clip = scroller.contentView
      let limit = max(0, document.frame.height - clip.bounds.height)
      clip.scroll(to: NSPoint(x: 0, y: min(max(0, newOffset), limit)))
      scroller.reflectScrolledClipView(clip)
      scrolled()
    }

    func showHeader(_ view: AnyView?, environment: EnvironmentValues) {
      header.show(view, environment: environment, in: document)
    }

    /// The scroller goes where the grid put itself: after a pinch, or when
    /// the photos above it turned out taller or lower.
    private func followGrid() {
      guard let grid = feeder.grid else { return }
      let shown = header.layout.height + grid.offset
      resizeDocument()
      if abs(shown - offset) > 0.01 { scroll(to: shown) }
    }

    private func headerResized(from old: RustGridHeaderLayout) {
      feeder.grid?.setTopInset(header.layout.height)
      let kept = old.offset(keeping: offset, newHeight: header.layout.height)
      resizeDocument()
      scroll(to: kept)
    }

    private func resizeDocument() {
      guard let grid = feeder.grid else { return }
      let size = NSSize(
        width: scroller.contentSize.width,
        height: header.layout.contentHeight(
          grid: grid.contentHeight, bottomInset: feeder.bottomInset))
      if document.frame.size != size { document.setFrameSize(size) }
    }

    /// Keeps the scroller as tall as the grid and at the grid's offset after
    /// the grid moves itself: a new folder, a resize, or a selection it
    /// scrolled into view. Left alone while a bounce pulls past either end.
    private func syncScroller() {
      guard let grid = feeder.grid else { return }
      resizeDocument()
      let limit = max(0, document.frame.height - scroller.contentView.bounds.height)
      let shown = header.layout.offset(from: offset, gridScroll: grid.scroll)
      guard offset >= 0, offset <= limit, abs(offset - shown) > 0.5 else { return }
      scroll(to: shown)
    }

    func teardown() {
      if let listing {
        place.leave(
          topPhotoID: feeder.topPhotoID,
          rest: .init(listing: listing, offset: offset, selectedID: feeder.selectedID))
      }
      NotificationCenter.default.removeObserver(
        self, name: NSView.boundsDidChangeNotification, object: scroller.contentView)
      displayLink?.invalidate()
      displayLink = nil
      feeder.teardown()
      header.remove()
    }

    func show(
      folders: [URL], photos: [AssetRef], spacing: RustGridSpacing?, level: RustGridLevel,
      source: (any ImageSource)?,
      selectedID: AssetRef.ID?, listing newListing: UInt64, colorScheme: ColorScheme
    ) {
      feeder.colorScheme = colorScheme
      feeder.setSpacing(spacing)
      feeder.setLevel(level)
      scrolled()
      let isNewFolder = listing != nil && listing != newListing
      listing = newListing
      let selectedKey = feeder.key(at: selected)
      let changed = feeder.show(
        folders: folders, photos: photos, source: source, selectedID: selectedID)
      if changed != .none {
        // The grid keeps its highlight on a tile it kept, so Return opens it.
        selected = changed == .kept ? feeder.index(ofKey: selectedKey) : nil
        syncScroller()
        // The grid started over and forgot how far the header pushes its tiles.
        scrolled()
      }
      // The same folder listed again stays where the reader is; another
      // folder, or another filter or order, starts at the top.
      if changed == .kept ? !isNewFolder : isNewFolder && header.layout.height > 0 {
        scroll(to: 0)
      }
    }

    func showHoldings(_ holdings: [URL: String]) { feeder.folderHoldings = holdings }

    private func open(_ index: Int?) {
      switch feeder.item(at: index) {
      case .folder(let url): onOpenFolder(url)
      case .photo(let asset): onOpen(asset)
      case nil: break
      }
    }

    @objc private func tick(_ link: CADisplayLink) {
      if let move = feeder.revealSelection(under: header.layout, at: offset) { follow(move) }
      feeder.tick(at: link.targetTimestamp)
      guard let grid = feeder.grid else { return }
      if !grid.isZooming { syncScroller() }
      header.follow(grid, scrollerOffset: offset)
    }

    private func follow(_ move: RustGridMove) {
      selected = move.index
      resizeDocument()
      scroll(to: move.offset)
    }

    // MARK: Input

    override func mouseDown(with event: NSEvent) {
      window?.makeFirstResponder(self)
      guard let grid = feeder.grid else { return }
      guard document.convert(event.locationInWindow, from: nil).y >= header.layout.height else {
        return
      }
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

    override func magnify(with event: NSEvent) {
      guard let grid = feeder.grid else { return }
      switch event.phase {
      case .began:
        pinchScale = 1
        grid.setCalm(NSWorkspace.shared.accessibilityDisplayShouldReduceMotion)
        _ = grid.pinchBegin(at: convert(event.locationInWindow, from: nil))
      case .changed:
        pinchScale *= max(0.1, 1 + event.magnification)
        grid.pinchMove(
          to: convert(event.locationInWindow, from: nil), scale: pinchScale, time: event.timestamp)
      default:
        grid.pinchEnd(time: event.timestamp)
        if grid.takeMoved() { followGrid() }
      }
    }

    /// The + and - keys go one level larger or smaller.
    private func zoomStep(for event: NSEvent) -> Int? {
      switch event.charactersIgnoringModifiers {
      case "+", "=": -1
      case "-": 1
      default: nil
      }
    }

    override func keyDown(with event: NSEvent) {
      guard feeder.grid != nil else { return super.keyDown(with: event) }
      let step: (columns: Int, rows: Int)? =
        switch event.specialKey {
        case .leftArrow?: (-1, 0)
        case .rightArrow?: (1, 0)
        case .upArrow?: (0, -1)
        case .downArrow?: (0, 1)
        default: nil
        }
      if let step {
        let move = feeder.move(under: header.layout, at: offset) {
          $0.moveSelection(columns: step.columns, rows: step.rows)
        }
        guard let move, feeder.item(at: move.index) != nil else { return }
        follow(move)
        feeder.noteSelection(move.index)
        if let asset = feeder.asset(at: move.index) { onSelect(asset) }
        return
      }
      if event.specialKey == .carriageReturn || event.specialKey == .enter,
        feeder.item(at: selected) != nil
      {
        open(selected)
        return
      }
      if let step = zoomStep(for: event), let grid = feeder.grid {
        grid.setCalm(NSWorkspace.shared.accessibilityDisplayShouldReduceMotion)
        grid.zoomStep(step)
        return
      }
      super.keyDown(with: event)
    }
  }
#endif
