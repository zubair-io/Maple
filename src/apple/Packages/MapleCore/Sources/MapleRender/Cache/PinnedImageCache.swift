// PinnedImageCache.swift — decoded thumbnail bitmaps under a byte budget that
// never evicts what is on screen (#6464, audit A38).
//
// The `NSCache` this replaces held 64 MB (about 90 tiles) and evicted in no
// particular order, so a dense grid scrolled back past 90 tiles found blanks,
// and memory pressure could drop a tile that was still showing. Here eviction
// is least recently used and skips every key `isPinned` names; with only
// pinned bitmaps left the cache stays over budget rather than blank a tile.

import CoreGraphics
import Foundation
import MapleFormats

final class PinnedImageCache: @unchecked Sendable {
  private struct Entry {
    let image: CGImage
    let bytes: Int
  }

  let limitBytes: Int
  private let isPinned: @Sendable (String) -> Bool
  private let lock = NSLock()
  private var entries = RecencyOrderedStore<String, Entry>(capacity: .max)
  private var used = 0

  init(limitBytes: Int, isPinned: @escaping @Sendable (String) -> Bool) {
    self.limitBytes = limitBytes
    self.isPinned = isPinned
  }

  var usedBytes: Int { lock.withLock { used } }
  var count: Int { lock.withLock { entries.count } }

  func object(forKey key: String) -> CGImage? {
    lock.withLock { entries.touch(key)?.image }
  }

  func set(_ image: CGImage, forKey key: String) {
    let bytes = image.bytesPerRow * image.height
    lock.withLock {
      used -= entries.peek(key)?.bytes ?? 0
      entries.set(Entry(image: image, bytes: bytes), for: key)
      used += bytes
      evictUnpinned(downTo: limitBytes)
    }
  }

  func remove(forKey key: String) {
    lock.withLock {
      used -= entries.peek(key)?.bytes ?? 0
      entries.remove(key)
    }
  }

  func removeAll(where shouldRemove: (String) -> Bool) {
    lock.withLock {
      for key in entries.keysOldestFirst where shouldRemove(key) {
        used -= entries.peek(key)?.bytes ?? 0
        entries.remove(key)
      }
    }
  }

  func trim(to bytes: Int) {
    lock.withLock { evictUnpinned(downTo: bytes) }
  }

  private func evictUnpinned(downTo bytes: Int) {
    while used > bytes, let evicted = entries.removeOldest(where: { !isPinned($0) }) {
      used -= evicted.value.bytes
    }
  }
}
