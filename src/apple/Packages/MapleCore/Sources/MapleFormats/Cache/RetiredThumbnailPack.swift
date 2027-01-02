// RetiredThumbnailPack.swift — deletes the second thumbnail copy earlier
// versions kept under Caches (#6973). Thumbnails live in `.maple/thumbs/` only.

import Foundation

public enum RetiredThumbnailPack {
  public static func remove(
    fromCaches caches: URL? = FileManager.default.urls(
      for: .cachesDirectory, in: .userDomainMask
    ).first
  ) {
    guard let caches else { return }
    try? FileManager.default.removeItem(
      at: caches.appendingPathComponent("app.justmaple.aperture/thumb-pack", isDirectory: true))
  }
}
