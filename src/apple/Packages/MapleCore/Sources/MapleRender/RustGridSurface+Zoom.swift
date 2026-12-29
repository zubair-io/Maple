// RustGridSurface+Zoom.swift — pinch to zoom on the shared Rust photo grid
// (#6876). The fingers go in, and the grid places every photo until it rests
// at a level again: whole photos one to a row, or squares in several sizes.

import CoreGraphics
import Foundation
import ImageIO
import RawPipeline

/// An uncropped photo for the largest zoom.
public struct RustGridPhoto: Sendable {
  public let width: Int
  public let height: Int
  public let rgba: [UInt8]

  public init(width: Int, height: Int, rgba: [UInt8]) {
    self.width = width
    self.height = height
    self.rgba = rgba
  }

  /// `data` decoded upright and no longer than `side` on its long edge.
  public init?(data: Data, side: Int) {
    let options: [CFString: Any] = [
      kCGImageSourceCreateThumbnailFromImageAlways: true,
      kCGImageSourceThumbnailMaxPixelSize: side,
      kCGImageSourceCreateThumbnailWithTransform: true,
    ]
    guard let source = CGImageSourceCreateWithData(data as CFData, nil),
      let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary),
      let rgba = RustGridSurface.pixels(
        of: image, width: image.width, height: image.height,
        in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
    else { return nil }
    self.init(width: image.width, height: image.height, rgba: rgba)
  }
}

extension RustGridSurface {
  /// `zoom` at the host's own spacing.
  public nonisolated static let ownZoom: CGFloat = -1

  /// Two fingers came down around `point` of the viewport; false when there
  /// is no photo to zoom. Until `pinchEnd` the grid ignores its scroller.
  public func pinchBegin(at point: CGPoint) -> Bool {
    maple_grid_pinch_begin(handle, Float(point.x), Float(point.y))
  }

  /// `point` is the fingers' middle and `scale` how far apart they are
  /// against the start; `time` is in seconds.
  public func pinchMove(to point: CGPoint, scale: CGFloat, time: TimeInterval) {
    maple_grid_pinch_move(handle, Float(point.x), Float(point.y), Float(scale), time)
  }

  public func pinchEnd(time: TimeInterval) {
    maple_grid_pinch_end(handle, time)
  }

  /// One level larger (-1) or smaller (1).
  public func zoomStep(_ step: Int) {
    maple_grid_zoom_step(handle, Int32(clamping: step))
  }

  /// Moves the zoom on by `seconds`, once per display refresh; returns
  /// whether it is still moving.
  @discardableResult
  public func advance(by seconds: TimeInterval) -> Bool {
    maple_grid_advance(handle, Float(seconds))
  }

  public var isZooming: Bool { maple_grid_is_zooming(handle) }

  /// True once after the grid changed its own offset or height, which the
  /// host's scroller then takes over.
  public func takeMoved() -> Bool { maple_grid_take_moved(handle) }

  /// Points down from the first row; negative while a header is in view.
  public var offset: CGFloat { CGFloat(maple_grid_offset(handle)) }

  /// Where a header above the first row is drawn while the grid zooms, on the
  /// same scale as `offset`.
  public var visualOffset: CGFloat { CGFloat(maple_grid_visual_scroll(handle)) }

  /// The height of a header that scrolls with the first row.
  public func setTopInset(_ inset: CGFloat) {
    maple_grid_set_top_inset(handle, Float(inset))
  }

  /// Settles without a bounce, for Reduce Motion.
  public func setCalm(_ calm: Bool) {
    maple_grid_set_calm(handle, calm)
  }

  /// The reader's level: 0 for whole photos, `ownZoom`, or else the columns
  /// across when the host fixes those and a tile's side when it doesn't.
  public var zoom: CGFloat {
    get { CGFloat(maple_grid_zoom(handle)) }
    set { maple_grid_set_zoom(handle, Float(newValue)) }
  }

  /// Columns at the level shown now, 1 for whole photos.
  public var columns: Int { Int(maple_grid_columns(handle)) }

  /// The width over the height of a photo, as soon as it is known.
  public func setAspect(_ index: Int, _ aspect: CGFloat) {
    maple_grid_set_aspect(handle, UInt32(index), Float(aspect))
  }

  /// The longest edge, in pixels, of what `deliverWhole` takes.
  public var wholeSide: Int { Int(maple_grid_whole_side(handle)) }

  /// The next photo to load whole, or nil. Ends in `deliverWhole` or
  /// `failWhole`.
  public func nextWholeRequest() -> Int? {
    let id = maple_grid_next_whole_request(handle)
    return id < 0 ? nil : Int(id)
  }

  /// A whole photo nobody waits for any more. Stop its load, and ask until
  /// `nil` before `nextWholeRequest`.
  public func nextWholeDropped() -> Int? {
    let id = maple_grid_next_whole_dropped(handle)
    return id < 0 ? nil : Int(id)
  }

  /// Returns whether the grid kept it. A quick stand-in (`isSharp` false) is
  /// drawn until the sharp photo replaces it.
  @discardableResult
  public func deliverWhole(_ index: Int, _ photo: RustGridPhoto, isSharp: Bool) -> Bool {
    photo.rgba.withUnsafeBufferPointer { buffer in
      maple_grid_deliver_whole(
        handle, UInt32(index), UInt32(clamping: photo.width), UInt32(clamping: photo.height),
        buffer.baseAddress, UInt(buffer.count), isSharp) == 1
    }
  }

  /// The load takes long and leaves its place to the next photo.
  public func waitWhole(_ index: Int) {
    maple_grid_wait_whole(handle, UInt32(index))
  }

  public func failWhole(_ index: Int) {
    maple_grid_fail_whole(handle, UInt32(index))
  }
}
