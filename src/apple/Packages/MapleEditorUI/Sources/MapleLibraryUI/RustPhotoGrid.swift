// RustPhotoGrid.swift — Browse's photo grid drawn by the shared Rust surface
// (#6600 Mac, #6604 iPhone/iPad; epic #6556), behind Settings → General →
// "Rust grid (experimental)".
//
// The Rust side owns layout, selection, what to load next, the tile atlas and
// drawing. `RustGridFeeder` keeps it fed with tiles from the same
// ThumbnailProvider the SwiftUI grid uses; each platform's host view owns the
// CAMetalLayer, scrolling and input. Sub-folders come first, as the
// `FolderTile` design the host draws itself (#6628, #6688). First cut: no badges, drag, a menu only on iOS,
// multi-select or accessibility per tile — the SwiftUI grid stays the
// default for those, and stands in while photos are being selected (#6858).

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

/// How far the reader pinched in or out, as `RustGridSurface.zoom` has it, and
/// where a new level is kept.
struct RustGridLevel {
  private static let defaultsKey = "cm.browse.rustGridZoom"

  var zoom: CGFloat
  var onChange: (CGFloat) -> Void

  /// Browse's own level, the same in every folder.
  static var remembered: Self {
    let stored = UserDefaults.standard.object(forKey: defaultsKey) as? Double
    return Self(zoom: stored.map { CGFloat($0) } ?? RustGridSurface.ownZoom) {
      UserDefaults.standard.set(Double($0), forKey: defaultsKey)
    }
  }
}

/// A tile the grid selected, and the scroller offset that shows it.
struct RustGridMove: Equatable {
  var index: Int
  var offset: CGFloat
}

/// Owns the Rust grid and the folders and photos it shows, and makes the
/// tiles it asks for. One per host view.
@MainActor
final class RustGridFeeder {
  private let loads: RustGridLoads
  private let wholes: RustGridWholes
  private(set) var grid: RustGridSurface?
  private var folders: [URL] = []
  private var assets: [AssetRef] = []
  /// What each tile shows, folders first, the same in every listing of it.
  private var keys: [String] = []
  private var spacing: RustGridSpacing?
  private var source: (any ImageSource)?
  /// Folder tiles are drawn in the scheme's colours, so a change makes them
  /// again.
  var colorScheme: ColorScheme = .dark {
    didSet {
      guard colorScheme != oldValue else { return }
      grid?.setLight(colorScheme == .light)
      guard !folders.isEmpty else { return }
      let photos = folders.count..<folders.count + assets.count
      keep(previous: folders.map { _ in nil } + photos.map { $0 })
    }
  }
  /// What each folder holds, such as "3 photos", once counted.
  var folderHoldings: [URL: String] = [:] {
    didSet { if folderHoldings != oldValue { redrawFolders(heldBefore: oldValue) } }
  }
  private(set) var selectedID: AssetRef.ID?
  private var revealPending = false
  private var staysPut = false
  /// Room kept below the last row, for a bar floating over the grid.
  var bottomInset: CGFloat = 0 {
    didSet { if bottomInset != oldValue { grid?.setBottomInset(bottomInset) } }
  }
  /// The level the reader pinched to, as `RustGridSurface.zoom` has it.
  private var zoom = RustGridSurface.ownZoom
  /// Told of the reader's new level once the grid rests there.
  var onZoom: (CGFloat) -> Void = { _ in }
  /// Told when the grid moved itself, for the host's scroller to follow.
  var onMoved: () -> Void = {}
  private var isZooming = false
  private var lastTick: CFTimeInterval?
  private var isAdvancing = false
  private var stats = RustGridTimings()
  /// Whether a scroll has drawn since the last refresh.
  private var hasDrawn = false
  private(set) var framesDrawn = 0
  private var check: Task<Void, Never>?

  convenience init(provider: ThumbnailProvider) {
    self.init(
      loads: RustGridLoads { await provider.thumbnail(for: $0, initialImage: $1) },
      wholes: RustGridWholes(provider: provider))
  }

  init(loads: RustGridLoads, wholes: RustGridWholes) {
    self.loads = loads
    self.wholes = wholes
    loads.onTile = { [weak self] in self?.stats.tile($0) }
  }

  /// Opens the grid on `layer` the first time a host is on screen.
  func attach(to layer: CAMetalLayer, screenSize: CGSize) {
    guard grid == nil else { return }
    layer.colorspace = CGColorSpace(name: CGColorSpace.sRGB)
    layer.isOpaque = true
    grid = RustGridSurface(layer: layer, screenSize: screenSize)
    if let spacing { apply(spacing) }
    if bottomInset > 0 { grid?.setBottomInset(bottomInset) }
    grid?.setLight(colorScheme == .light)
    grid?.zoom = zoom
    startOver()
  }

  private func startOver() {
    check?.cancel()
    loads.stopAll()
    wholes.stopAll()
    grid?.setItems(folders: folders.count, photos: assets.count)
    revealPending = true
  }

  private func startFolder(_ index: Int, url: URL, side: Int) {
    loads.startFolder(
      index, url: url, holding: folderHoldings[url], side: side, colorScheme: colorScheme)
  }

  private func redrawFolders(heldBefore: [URL: String]) {
    guard let grid else { return }
    for (index, url) in folders.enumerated() where heldBefore[url] != folderHoldings[url] {
      if loads.isLoading(index) {
        startFolder(index, url: url, side: grid.cell)
      } else {
        grid.reload(index)
      }
    }
  }

  private func keep(previous: [Int?]) {
    loads.move(previous: previous)
    // The grid asks again for the whole photos it still wants.
    wholes.stopAll()
    grid?.keepItems(folders: folders.count, photos: assets.count, previous: previous)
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

  /// Goes to the level the host remembers, unless the grid is there already.
  func setLevel(_ level: RustGridLevel) {
    onZoom = level.onChange
    setZoom(level.zoom)
  }

  func setZoom(_ newZoom: CGFloat) {
    guard newZoom != zoom else { return }
    zoom = newZoom
    grid?.zoom = newZoom
  }

  func teardown() {
    check?.cancel()
    loads.stopAll()
    wholes.stopAll()
    grid = nil
  }

  enum Change {
    case none
    /// Some of the items were here before; they keep their tiles and the
    /// grid its place.
    case kept
    case startedOver
  }

  /// A folder listed again, as when a file in it changes, has new photo ids
  /// for the same photos, so what stays is told by `keys`. A new folder or a
  /// selection made elsewhere (such as the photo a viewer was showing) is
  /// scrolled into view on the next tick.
  @discardableResult
  func show(
    folders newFolders: [URL], photos newAssets: [AssetRef],
    source newSource: (any ImageSource)?, selectedID newSelection: AssetRef.ID?
  ) -> Change {
    let sourceKept = (source as AnyObject?) === (newSource as AnyObject?)
    source = newSource
    let selectedKey = photoKey(of: selectedID)
    let selectionMoved = newSelection != selectedID
    selectedID = newSelection
    guard newFolders != folders || newAssets.map(\.id) != assets.map(\.id) else {
      if selectionMoved { revealPending = true }
      return .none
    }
    let oldIndices = Dictionary(
      keys.enumerated().map { ($1, $0) }, uniquingKeysWith: { first, _ in first })
    folders = newFolders
    assets = newAssets
    keys = folders.map { "folder:" + $0.path } + assets.map(key(of:))
    if selectionMoved, newSelection == nil || photoKey(of: newSelection) != selectedKey {
      revealPending = true
    }
    let previous = keys.map { oldIndices[$0] }
    guard sourceKept, previous.contains(where: { $0 != nil }),
      Set(keys).count == keys.count
    else {
      stats = RustGridTimings()
      staysPut = false
      startOver()
      return .startedOver
    }
    keep(previous: previous)
    reloadChangedFiles()
    return .kept
  }

  /// Another app may have replaced a photo or its edits, which is often why
  /// the folder is listed again, so kept tiles are compared with their files.
  private func reloadChangedFiles() {
    check?.cancel()
    check = Task { [weak self, loads] in
      let changed = await loads.changedSinceLoaded()
      guard !Task.isCancelled, !changed.isEmpty, let self else { return }
      for index in changed {
        self.loads.stop(index)
        self.wholes.stop(index)
        self.grid?.reload(index)
      }
    }
  }

  private func key(of asset: AssetRef) -> String {
    let item = PhotoGridItem(local: asset, source: source, overlays: .init())
    return "photo:"
      + DevelopedImageRevision.shared.reloadKey(
        for: item.id, source: item.thumbnailSource)
  }

  /// The name a tile keeps while its place in the listing changes.
  func key(at index: Int?) -> String? {
    index.flatMap { keys.indices.contains($0) ? keys[$0] : nil }
  }

  func index(ofKey key: String?) -> Int? {
    key.flatMap { keys.firstIndex(of: $0) }
  }

  private func photoKey(of id: AssetRef.ID?) -> String? {
    id.flatMap { id in assets.firstIndex { $0.id == id } }.map { keys[folders.count + $0] }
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

  /// The photo in the first row on screen, or the first photo while the top
  /// row still holds folders; nil at the top.
  var topPhotoID: AssetRef.ID? {
    guard let grid, grid.scroll > 0, let first = grid.firstShown else { return nil }
    return asset(at: max(folders.count, first))?.id
  }

  /// Moves the tiles with a scroll, in the same callback. A refresh has one
  /// free drawable: a second frame would make the main thread wait for the
  /// next refresh, so what comes later is drawn then.
  func scrolled() {
    guard !isAdvancing else { return }
    advance(draws: !hasDrawn)
    hasDrawn = true
  }

  /// Called once per display refresh; draws unless a scroll already has.
  func tick(at time: CFTimeInterval = CACurrentMediaTime()) {
    if let grid {
      let isStillZooming = grid.advance(by: time - (lastTick ?? time))
      if isZooming, !isStillZooming { reportZoom() }
      isZooming = isStillZooming
    }
    lastTick = time
    advance(draws: !hasDrawn)
    hasDrawn = false
  }

  private func reportZoom() {
    guard let grid, grid.zoom != zoom else { return }
    zoom = grid.zoom
    onZoom(zoom)
  }

  /// Starts every tile the grid wants and draws if anything changed.
  private func advance(draws: Bool) {
    guard let grid else { return }
    isAdvancing = true
    defer { isAdvancing = false }
    loads.apply(to: grid)
    wholes.apply(to: grid)
    if grid.takeMoved() { onMoved() }
    while let index = grid.nextDropped() { loads.stop(index) }
    while let index = grid.nextRequest() {
      switch item(at: index) {
      case .folder(let url):
        startFolder(index, url: url, side: grid.cell)
      case .photo(let asset):
        let item = PhotoGridItem(local: asset, source: source, overlays: .init())
        loads.startPhoto(index, source: item.thumbnailSource, side: grid.cell)
      case nil:
        grid.fail(index)
      }
    }
    while let index = grid.nextWholeDropped() { wholes.stop(index) }
    while let index = grid.nextWholeRequest() {
      guard let asset = asset(at: index) else {
        grid.failWhole(index)
        continue
      }
      let item = PhotoGridItem(local: asset, source: source, overlays: .init())
      wholes.start(index, source: item.thumbnailSource, side: grid.wholeSide)
    }
    guard draws else { return }
    let start = CACurrentMediaTime()
    if grid.render() {
      framesDrawn += 1
      stats.frame(CACurrentMediaTime() - start)
    }
  }

  /// The reader is back where they left the grid; a photo that was selected
  /// then is marked again without scrolling to it.
  func resume(_ rest: RustGridPlace.Rest) {
    staysPut = rest.selectedID == selectedID
  }

  /// Scrolls to the selected photo if it changed elsewhere; nil when it did
  /// not. A header in view stays when the first tile is the selected one, as
  /// it is after a folder loads.
  func revealSelection(under header: RustGridHeaderLayout, at offset: CGFloat) -> RustGridMove? {
    guard revealPending, grid != nil else { return nil }
    revealPending = false
    defer { staysPut = false }
    guard let selectedID, let photo = assets.firstIndex(where: { $0.id == selectedID }) else {
      return nil
    }
    let index = folders.count + photo
    guard let move = move(under: header, at: offset, { $0.select(index) }) else { return nil }
    return staysPut || (index == 0 && header.covered(at: offset) > 0)
      ? RustGridMove(index: index, offset: offset) : move
  }

  /// Runs a selection that scrolls its tile into view. The grid takes the
  /// whole viewport for its own, so the part a header pushes off the bottom is
  /// kept clear like a bar floating there.
  func move(
    under header: RustGridHeaderLayout, at offset: CGFloat, _ select: (RustGridSurface) -> Int?
  ) -> RustGridMove? {
    guard let grid else { return nil }
    let covered = header.covered(at: offset)
    if covered > 0 { grid.setBottomInset(bottomInset + covered) }
    let index = select(grid)
    let scroll = grid.scroll
    if covered > 0 { grid.setBottomInset(bottomInset) }
    return index.map {
      RustGridMove(index: $0, offset: header.offset(from: offset, gridScroll: scroll))
    }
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
