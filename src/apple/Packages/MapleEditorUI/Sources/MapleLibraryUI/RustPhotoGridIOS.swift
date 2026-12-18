// RustPhotoGridIOS.swift — the iPhone/iPad host for the Rust photo grid
// (#6604). The grid draws into a CAMetalLayer that runs to the bottom of the
// screen, under the tab bar, as the SwiftUI grid does; the bottom safe area
// becomes room below the last row. A transparent UIScrollView over it
// supplies touch scrolling with momentum and bounce, and only its content
// offset reaches the grid, drawn in the same callback so the tiles move with
// the finger. A tap opens the folder or photo under the finger.

#if os(iOS)
  import MapleCanvasUI
  import MapleLibrary
  import MapleRender
  import QuartzCore
  import SwiftUI
  import UIKit

  struct RustPhotoGrid: UIViewRepresentable {
    let folders: [URL]
    /// The phone lists folders last-first (#782).
    var foldersReversed = false
    let assets: [AssetRef]
    /// The phone Library's fixed columns and hairline gaps; nil keeps the
    /// adaptive columns.
    var spacing: RustGridSpacing? = nil
    let source: (any ImageSource)?
    let selectedID: AssetRef.ID?
    let provider: ThumbnailProvider
    /// The photo under a tap, with the tap point in window space.
    let onOpen: (AssetRef, CGRect) -> Void
    let onOpenFolder: (URL) -> Void

    func makeUIView(context: Context) -> RustGridHostUIView {
      RustGridHostUIView(feeder: RustGridFeeder(provider: provider))
    }

    func updateUIView(_ view: RustGridHostUIView, context: Context) {
      view.onOpen = onOpen
      view.onOpenFolder = onOpenFolder
      view.show(
        folders: foldersReversed ? folders.reversed() : folders, photos: assets, spacing: spacing,
        source: source,
        selectedID: selectedID,
        colorScheme: context.environment.colorScheme)
    }

    static func dismantleUIView(_ view: RustGridHostUIView, coordinator: ()) {
      view.teardown()
    }
  }

  private final class MetalLayerView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }
    var metalLayer: CAMetalLayer { layer as! CAMetalLayer }
  }

  final class RustGridHostUIView: UIView, UIScrollViewDelegate {
    private let feeder: RustGridFeeder
    private let canvas = MetalLayerView()
    private let scroller = UIScrollView()
    private var displayLink: CADisplayLink?
    var onOpen: (AssetRef, CGRect) -> Void = { _, _ in }
    var onOpenFolder: (URL) -> Void = { _ in }

    init(feeder: RustGridFeeder) {
      self.feeder = feeder
      super.init(frame: .zero)
      canvas.isUserInteractionEnabled = false
      scroller.backgroundColor = .clear
      scroller.contentInsetAdjustmentBehavior = .never
      scroller.alwaysBounceVertical = true
      scroller.delegate = self
      scroller.addGestureRecognizer(
        UITapGestureRecognizer(target: self, action: #selector(tapped(_:))))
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
      grid.setBottomInset(bottom)
      syncContentSize()
    }

    func teardown() {
      displayLink?.invalidate()
      displayLink = nil
      feeder.teardown()
    }

    func show(
      folders: [URL], photos: [AssetRef], spacing: RustGridSpacing?, source: (any ImageSource)?,
      selectedID: AssetRef.ID?, colorScheme: ColorScheme
    ) {
      feeder.colorScheme = colorScheme
      feeder.setSpacing(spacing)
      syncContentSize()
      guard
        feeder.show(folders: folders, photos: photos, source: source, selectedID: selectedID)
      else { return }
      scroller.contentOffset = .zero
      syncContentSize()
    }

    private func syncContentSize() {
      guard let grid = feeder.grid else { return }
      scroller.contentSize = CGSize(width: scroller.bounds.width, height: grid.contentHeight)
    }

    func scrollViewDidScroll(_ scrollView: UIScrollView) {
      guard let grid = feeder.grid, grid.scroll != scrollView.contentOffset.y else { return }
      grid.scroll = scrollView.contentOffset.y
      feeder.tick()
    }

    @objc private func tick(_ link: CADisplayLink) {
      guard feeder.tick() != nil, let grid = feeder.grid else { return }
      syncContentSize()
      scroller.contentOffset.y = grid.scroll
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
#endif
