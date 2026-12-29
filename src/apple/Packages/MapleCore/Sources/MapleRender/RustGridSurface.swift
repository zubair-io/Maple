// RustGridSurface.swift — the shared Rust photo grid (#6600, epic #6556)
// drawn into a host CAMetalLayer. Layout, selection, what to load next, the
// tile atlas and drawing all live in `maple-surfaces`; the host scrolls,
// decodes tiles and hands them back. Main thread only.

import CoreGraphics
import Foundation
import QuartzCore
import RawPipeline
import os

private let renderLogger = Logger(subsystem: "app.justmaple.aperture", category: "rust-grid")

@MainActor
public final class RustGridSurface {
  let handle: OpaquePointer
  /// Side, in pixels, of the square RGBA8 tiles `deliver` takes.
  public let cell: Int

  /// `screenSize` (points) is the largest window the grid will fill; the
  /// tile atlas holds every tile it can show plus prefetch.
  public init?(layer: CAMetalLayer, screenSize: CGSize) {
    guard
      let handle = maple_grid_create(
        Unmanaged.passUnretained(layer).toOpaque(),
        Float(screenSize.width), Float(screenSize.height))
    else {
      let message = maple_last_error().map { String(cString: $0) } ?? "unknown error"
      renderLogger.error("rust grid create failed: \(message, privacy: .public)")
      return nil
    }
    self.handle = handle
    self.cell = Int(maple_grid_cell(handle))
  }

  deinit {
    maple_grid_destroy(handle)
  }

  public func resize(_ size: CGSize, scale: CGFloat) {
    maple_grid_resize(handle, Float(size.width), Float(size.height), Float(scale))
  }

  /// Starts over with `folders` folder tiles followed by `photos` photos.
  public func setItems(folders: Int, photos: Int) {
    maple_grid_set_items(handle, UInt32(clamping: folders), UInt32(clamping: photos))
  }

  /// Lists the items anew where the reader is. `previous` holds the index each
  /// item had before, folders first, or nil for a new one; items that stay
  /// keep their tiles and loads.
  public func keepItems(folders: Int, photos: Int, previous: [Int?]) {
    precondition(previous.count == folders + photos)
    let indices = previous.map { $0.map { Int32(clamping: $0) } ?? -1 }
    indices.withUnsafeBufferPointer {
      maple_grid_keep_items(
        handle, UInt32(clamping: folders), UInt32(clamping: photos), $0.baseAddress)
    }
  }

  /// Photo tiles `columns` across (nil for adaptive columns at least 180 pt
  /// wide), with `gap`, `padding` and corner `radius` in points.
  public func setSpacing(columns: Int?, gap: CGFloat, padding: CGFloat, radius: CGFloat) {
    maple_grid_set_spacing(
      handle, UInt32(clamping: columns ?? 0), Float(gap), Float(padding), Float(radius))
  }

  /// Draws in the light or the dark theme's colours; dark until set.
  public func setLight(_ light: Bool) {
    maple_grid_set_light(handle, light)
  }

  /// Room in points kept below the last row, for a bar floating over the grid.
  public func setBottomInset(_ inset: CGFloat) {
    maple_grid_set_bottom_inset(handle, Float(inset))
  }

  public var scroll: CGFloat {
    get { CGFloat(maple_grid_scroll(handle)) }
    set { maple_grid_set_scroll(handle, Float(newValue)) }
  }

  /// Follows a native scroller's offset. Past either end, during an elastic
  /// bounce, the grid stays clamped and draws its tiles pulled by the rest.
  public func follow(scrollerOffset offset: CGFloat) {
    scroll = offset
    maple_grid_set_overscroll(handle, Float(offset - scroll))
  }

  public var contentHeight: CGFloat { CGFloat(maple_grid_content_height(handle)) }

  /// The first item of the topmost row on screen, or `nil` when the grid is empty.
  public var firstShown: Int? {
    let id = maple_grid_first_shown(handle)
    return id < 0 ? nil : Int(id)
  }

  /// The next item whose load, or whose retries, the reader scrolled away
  /// from. Stop them, and ask until `nil` before `nextRequest`.
  public func nextDropped() -> Int? {
    let id = maple_grid_next_dropped(handle)
    return id < 0 ? nil : Int(id)
  }

  /// The next item index to decode, best first, or `nil` when nothing is wanted.
  public func nextRequest() -> Int? {
    let id = maple_grid_next_request(handle)
    return id < 0 ? nil : Int(id)
  }

  /// `rgba` is `cell` × `cell` RGBA8. Returns whether the grid kept it.
  @discardableResult
  public func deliver(_ index: Int, rgba: [UInt8]) -> Bool {
    rgba.withUnsafeBufferPointer { buffer in
      maple_grid_deliver(handle, UInt32(index), buffer.baseAddress, UInt(buffer.count)) == 1
    }
  }

  /// A quick stand-in, drawn until `deliver` replaces it; the load goes on.
  @discardableResult
  public func deliverPreview(_ index: Int, rgba: [UInt8]) -> Bool {
    rgba.withUnsafeBufferPointer { buffer in
      maple_grid_deliver_preview(handle, UInt32(index), buffer.baseAddress, UInt(buffer.count))
        == 1
    }
  }

  /// The load waits for a download or a retry and leaves its place to the
  /// next tile. It still ends in `deliver` or `fail`.
  public func wait(_ index: Int) {
    maple_grid_wait(handle, UInt32(index))
  }

  /// Shows the tile as unavailable until a later `deliver`.
  public func fail(_ index: Int) {
    maple_grid_fail(handle, UInt32(index))
  }

  /// Drops the tile of a photo that changed and asks for it again. Stop a
  /// load that was started for it.
  public func reload(_ index: Int) {
    maple_grid_reload(handle, UInt32(index))
  }

  /// Selects the tile under a viewport point (points); returns its index.
  public func click(at point: CGPoint) -> Int? {
    let id = maple_grid_click(handle, Float(point.x), Float(point.y))
    return id < 0 ? nil : Int(id)
  }

  public func moveSelection(columns: Int, rows: Int) -> Int? {
    let id = maple_grid_move_selection(handle, Int32(columns), Int32(rows))
    return id < 0 ? nil : Int(id)
  }

  /// Selects a tile and scrolls it into view; returns it, or nil when the
  /// index is out of range.
  @discardableResult
  public func select(_ index: Int) -> Int? {
    guard index >= 0 else { return nil }
    let id = maple_grid_select(handle, UInt32(index))
    return id < 0 ? nil : Int(id)
  }

  /// Has the grid drawn on its own thread if anything changed; returns whether
  /// anything did. Never waits for the display.
  @discardableResult
  public func render() -> Bool {
    let rc = maple_grid_render(handle)
    if rc < 0 || rc == 99 {
      let message = maple_last_error().map { String(cString: $0) } ?? "unknown error"
      renderLogger.error("rust grid render failed: \(message, privacy: .public)")
    }
    return rc == 1
  }

  /// Centre-crops `image` to a `side` × `side` sRGB RGBA8 tile.
  public nonisolated static func tile(from image: CGImage, side: Int) -> [UInt8]? {
    guard image.width > 0, image.height > 0 else { return nil }
    let fill = CGFloat(side) / CGFloat(min(image.width, image.height))
    let width = CGFloat(image.width) * fill
    let height = CGFloat(image.height) * fill
    return pixels(
      of: image, width: side, height: side,
      in: CGRect(
        x: (CGFloat(side) - width) / 2, y: (CGFloat(side) - height) / 2,
        width: width, height: height))
  }

  /// `image` across the full width of a `side` × `side` tile and aligned to
  /// its top, as the grid samples a folder tile.
  public nonisolated static func topAlignedTile(from image: CGImage, side: Int) -> [UInt8]? {
    guard image.width > 0, image.height > 0 else { return nil }
    let height = CGFloat(side) * CGFloat(image.height) / CGFloat(image.width)
    return pixels(
      of: image, width: side, height: side,
      in: CGRect(x: 0, y: CGFloat(side) - height, width: CGFloat(side), height: height))
  }

  nonisolated static func pixels(
    of image: CGImage, width: Int, height: Int, in rect: CGRect
  ) -> [UInt8]? {
    guard width > 0, height > 0, let space = CGColorSpace(name: CGColorSpace.sRGB) else {
      return nil
    }
    var pixels = [UInt8](repeating: 0, count: width * height * 4)
    let drawn = pixels.withUnsafeMutableBytes { buffer -> Bool in
      guard
        let context = CGContext(
          data: buffer.baseAddress, width: width, height: height, bitsPerComponent: 8,
          bytesPerRow: width * 4, space: space,
          bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
      else { return false }
      context.interpolationQuality = .high
      context.draw(image, in: rect)
      return true
    }
    return drawn ? pixels : nil
  }
}
