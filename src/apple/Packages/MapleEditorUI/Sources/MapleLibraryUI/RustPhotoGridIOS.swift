// RustPhotoGridIOS.swift — the iPhone/iPad host for the Rust photo grid
// (#6604). The grid draws into a CAMetalLayer that runs to the bottom of the
// screen, under the tab bar, as the SwiftUI grid does; the bottom safe area
// becomes room below the last row. A transparent UIScrollView over it
// supplies touch scrolling with momentum and bounce, and only its content
// offset reaches the grid, drawn in the same callback so the tiles move with
// the finger, past either end too. A tap opens the folder or photo under the
// finger. A host's folder header sits in the same scroller, above the tiles.

#if os(iOS)
  import MapleCanvasUI
  import MapleLibrary
  import MapleRender
  import QuartzCore
  import SwiftUI
  import UIKit

  struct RustPhotoGrid: UIViewRepresentable {
    let folders: [URL]
    var folderHoldings: [URL: String] = [:]
    /// The phone lists folders last-first (#782).
    var foldersReversed = false
    let assets: [AssetRef]
    /// The phone Library's fixed columns and hairline gaps; nil keeps the
    /// adaptive columns.
    var spacing: RustGridSpacing? = nil
    var level = RustGridLevel.remembered
    let source: (any ImageSource)?
    let selectedID: AssetRef.ID?
    let provider: ThumbnailProvider
    var header: AnyView? = nil
    let listing: UInt64
    let place: RustGridPlace
    /// The photo under a tap, with the tap point in window space.
    let onOpen: (AssetRef, CGRect) -> Void
    /// A held photo's menu; none when empty.
    var menuRows: (AssetRef) -> [PhotoMenuRow] = { _ in [] }
    let onOpenFolder: (URL) -> Void

    func makeUIView(context: Context) -> RustGridHostUIView {
      RustGridHostUIView(feeder: RustGridFeeder(provider: provider), place: place)
    }

    func updateUIView(_ view: RustGridHostUIView, context: Context) {
      view.onOpen = onOpen
      view.menuRows = menuRows
      view.onOpenFolder = onOpenFolder
      view.showHeader(header, environment: context.environment)
      view.show(
        folders: foldersReversed ? folders.reversed() : folders, photos: assets, spacing: spacing,
        level: level,
        source: source,
        selectedID: selectedID, listing: listing,
        colorScheme: context.environment.colorScheme)
      view.showHoldings(folderHoldings)
    }

    static func dismantleUIView(_ view: RustGridHostUIView, coordinator: ()) {
      view.teardown()
    }
  }

  private final class MetalLayerView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }
    var metalLayer: CAMetalLayer { layer as! CAMetalLayer }
  }

  final class RustGridHostUIView: UIView, UIScrollViewDelegate, UIGestureRecognizerDelegate {
    private let feeder: RustGridFeeder
    private let canvas = MetalLayerView()
    private let scroller = UIScrollView()
    private let header = RustGridHeaderHost()
    private let place: RustGridPlace
    private var listing: UInt64?
    private var displayLink: CADisplayLink?
    var onOpen: (AssetRef, CGRect) -> Void = { _, _ in }
    var menuRows: (AssetRef) -> [PhotoMenuRow] = { _ in [] }
    private let tap = UITapGestureRecognizer()
    /// Stands for the held photo, which is drawn and not a view.
    private let menuAnchor = UIView(frame: CGRect(x: 0, y: 0, width: 1, height: 1))
    var onOpenFolder: (URL) -> Void = { _ in }
    private let feedback = UISelectionFeedbackGenerator()
    private var columnsFelt = 0

    init(feeder: RustGridFeeder, place: RustGridPlace) {
      self.feeder = feeder
      self.place = place
      super.init(frame: .zero)
      canvas.isUserInteractionEnabled = false
      scroller.backgroundColor = .clear
      scroller.contentInsetAdjustmentBehavior = .never
      scroller.alwaysBounceVertical = true
      scroller.delegate = self
      tap.addTarget(self, action: #selector(tapped(_:)))
      tap.delegate = self
      scroller.addGestureRecognizer(tap)
      let pinch = UIPinchGestureRecognizer(target: self, action: #selector(pinched(_:)))
      pinch.delegate = self
      scroller.addGestureRecognizer(pinch)
      scroller.addInteraction(UIContextMenuInteraction(delegate: self))
      feeder.onMoved = { [weak self] in self?.followGrid() }
      header.onResize = { [weak self] old in self?.headerResized(from: old) }
      addSubview(canvas)
      addSubview(scroller)
      accessibilityIdentifier = "browse-rust-grid"
      scroller.accessibilityLabel = "Photo grid"
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    override func didMoveToWindow() {
      super.didMoveToWindow()
      displayLink?.invalidate()
      displayLink = nil
      guard let window else { return }
      let screen = window.windowScene?.screen.bounds.size ?? window.bounds.size
      let side = max(screen.width, screen.height)
      feeder.attach(to: canvas.metalLayer, screenSize: CGSize(width: side, height: side))
      header.join(self)
      setNeedsLayout()
      let link = CADisplayLink(target: self, selector: #selector(tick))
      link.preferredFrameRateRange = CAFrameRateRange(minimum: 60, maximum: 120, preferred: 120)
      link.add(to: .main, forMode: .common)
      displayLink = link
    }

    override func layoutSubviews() {
      super.layoutSubviews()
      let bottom = safeAreaInsets.bottom
      let area = bounds.inset(
        by: UIEdgeInsets(
          top: safeAreaInsets.top, left: safeAreaInsets.left, bottom: 0,
          right: safeAreaInsets.right))
      canvas.frame = area
      scroller.frame = area
      scroller.verticalScrollIndicatorInsets.bottom = bottom
      guard let grid = feeder.grid, area.width > 0, area.height > 0 else { return }
      let scale = window?.screen.scale ?? traitCollection.displayScale
      canvas.metalLayer.contentsScale = scale
      grid.resize(area.size, scale: scale)
      feeder.bottomInset = bottom
      header.setWidth(area.width)
      grid.setTopInset(header.layout.height)
      syncContentSize()
      if let listing, let rest = place.takeRest(listing: listing) {
        feeder.resume(rest)
        let limit = max(0, scroller.contentSize.height - area.height)
        scroller.contentOffset.y = min(max(0, rest.offset), limit)
      }
      follow()
    }

    private var offset: CGFloat { scroller.contentOffset.y }

    private func follow() {
      feeder.grid?.follow(scrollerOffset: header.layout.gridOffset(at: offset))
    }

    func showHeader(_ view: AnyView?, environment: EnvironmentValues) {
      header.show(view, environment: environment, in: scroller)
    }

    /// The scroller goes where the grid put itself: after a pinch, or when
    /// the photos above it turned out taller or lower.
    private func followGrid() {
      guard let grid = feeder.grid else { return }
      let shown = header.layout.height + grid.offset
      syncContentSize()
      if abs(shown - offset) > 0.01 { scroller.contentOffset.y = shown }
      follow()
    }

    private func headerResized(from old: RustGridHeaderLayout) {
      feeder.grid?.setTopInset(header.layout.height)
      let kept = old.offset(keeping: offset, newHeight: header.layout.height)
      syncContentSize()
      if kept != offset { scroller.contentOffset.y = kept }
      follow()
    }

    func teardown() {
      if let listing {
        place.leave(
          topPhotoID: feeder.topPhotoID,
          rest: .init(listing: listing, offset: offset, selectedID: feeder.selectedID))
      }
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
      let isNewFolder = listing != nil && listing != newListing
      listing = newListing
      feeder.colorScheme = colorScheme
      feeder.setSpacing(spacing)
      feeder.setLevel(level)
      syncContentSize()
      follow()
      let changed = feeder.show(
        folders: folders, photos: photos, source: source, selectedID: selectedID)
      guard changed != .none || (isNewFolder && header.layout.height > 0) else { return }
      // The same folder listed again stays where the reader is; another
      // folder, or another filter or order, starts at the top.
      if !(changed == .kept && isNewFolder) { scroller.contentOffset = .zero }
      syncContentSize()
      // The grid started over and forgot how far the header pushes its tiles.
      follow()
    }

    func showHoldings(_ holdings: [URL: String]) { feeder.folderHoldings = holdings }

    private func syncContentSize() {
      guard let grid = feeder.grid else { return }
      scroller.contentSize = CGSize(
        width: scroller.bounds.width,
        height: header.layout.contentHeight(
          grid: grid.contentHeight, bottomInset: feeder.bottomInset))
    }

    func scrollViewDidScroll(_ scrollView: UIScrollView) {
      follow()
      feeder.scrolled()
    }

    @objc private func tick(_ link: CADisplayLink) {
      if let move = feeder.revealSelection(under: header.layout, at: offset) {
        syncContentSize()
        scroller.contentOffset.y = move.offset
        follow()
      }
      feeder.tick(at: link.targetTimestamp)
      if let grid = feeder.grid { header.follow(grid, scrollerOffset: offset) }
    }

    func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool
    {
      recognizer is UIPinchGestureRecognizer || !header.contains(touch.view)
    }

    /// A second finger may join a scroll and turn it into a pinch.
    func gestureRecognizer(
      _ recognizer: UIGestureRecognizer,
      shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer
    ) -> Bool {
      recognizer is UIPinchGestureRecognizer && other === scroller.panGestureRecognizer
    }

    @objc private func pinched(_ recognizer: UIPinchGestureRecognizer) {
      guard let grid = feeder.grid else { return }
      let point = recognizer.location(in: canvas)
      switch recognizer.state {
      case .began:
        // Ends a scroll that still has momentum.
        scroller.setContentOffset(scroller.contentOffset, animated: false)
        grid.setCalm(UIAccessibility.isReduceMotionEnabled)
        guard grid.pinchBegin(at: point) else { return }
        scroller.isScrollEnabled = false
        recognizer.scale = 1
        columnsFelt = grid.columns
        feedback.prepare()
      case .changed:
        // One finger left, so the middle would jump to the other.
        guard recognizer.numberOfTouches > 1 else {
          recognizer.isEnabled = false
          recognizer.isEnabled = true
          return
        }
        grid.pinchMove(to: point, scale: recognizer.scale, time: CACurrentMediaTime())
        guard grid.columns != columnsFelt else { return }
        columnsFelt = grid.columns
        feedback.selectionChanged()
      default:
        grid.pinchEnd(time: CACurrentMediaTime())
        scroller.isScrollEnabled = true
        if grid.takeMoved() { followGrid() }
      }
    }

    @objc private func tapped(_ recognizer: UITapGestureRecognizer) {
      guard let grid = feeder.grid else { return }
      let point = recognizer.location(in: canvas)
      let index = grid.click(at: point)
      feeder.noteSelection(index)
      switch feeder.item(at: index) {
      case .folder(let url):
        onOpenFolder(url)
      case .photo(let asset):
        onOpen(asset, CGRect(origin: canvas.convert(point, to: nil), size: .zero))
      case nil:
        break
      }
    }
  }

  extension RustGridHostUIView: UIContextMenuInteractionDelegate {
    func contextMenuInteraction(
      _ interaction: UIContextMenuInteraction, configurationForMenuAtLocation location: CGPoint
    ) -> UIContextMenuConfiguration? {
      let rows = menuRows(at: interaction.location(in: canvas))
      guard !rows.isEmpty else { return nil }
      let menu = UIMenu(children: rows.map(\.menuAction))
      return UIContextMenuConfiguration(actionProvider: { _ in menu })
    }

    /// The menu of the photo at a point of the canvas, which it selects.
    func menuRows(at point: CGPoint) -> [PhotoMenuRow] {
      guard let grid = feeder.grid, !grid.isZooming,
        point.y >= header.layout.covered(at: offset)
      else { return [] }
      let index = grid.click(at: point)
      feeder.noteSelection(index)
      return feeder.asset(at: index).map(menuRows) ?? []
    }

    func contextMenuInteraction(
      _ interaction: UIContextMenuInteraction, configuration: UIContextMenuConfiguration,
      highlightPreviewForItemWithIdentifier identifier: any NSCopying
    ) -> UITargetedPreview? {
      anchorPreview(at: interaction.location(in: self))
    }

    func contextMenuInteraction(
      _ interaction: UIContextMenuInteraction, configuration: UIContextMenuConfiguration,
      dismissalPreviewForItemWithIdentifier identifier: any NSCopying
    ) -> UITargetedPreview? {
      anchorPreview(at: interaction.location(in: self))
    }

    private func anchorPreview(at point: CGPoint) -> UITargetedPreview {
      let parameters = UIPreviewParameters()
      parameters.backgroundColor = .clear
      parameters.shadowPath = UIBezierPath()
      return UITargetedPreview(
        view: menuAnchor, parameters: parameters,
        target: UIPreviewTarget(container: self, center: point))
    }

    /// Lifting the finger that opened the menu must not open the photo too.
    func contextMenuInteraction(
      _ interaction: UIContextMenuInteraction,
      willDisplayMenuFor configuration: UIContextMenuConfiguration,
      animator: (any UIContextMenuInteractionAnimating)?
    ) {
      tap.isEnabled = false
      tap.isEnabled = true
    }
  }
#endif
