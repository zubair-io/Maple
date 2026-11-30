import Foundation

package enum GridFilterSidecarStamp: Equatable, Sendable {
  case absent
  case present(modified: Date, size: Int, fileNumber: UInt64)

  package nonisolated static func current(for asset: AssetRef) -> Self? {
    guard let url = asset.primaryURL else { return nil }
    do {
      let attributes = try FileManager.default.attributesOfItem(
        atPath: SidecarPath.sidecarURL(for: url).path)
      guard let modified = attributes[.modificationDate] as? Date,
        let size = attributes[.size] as? NSNumber,
        let fileNumber = attributes[.systemFileNumber] as? NSNumber
      else { return nil }
      return .present(modified: modified, size: size.intValue, fileNumber: fileNumber.uint64Value)
    } catch let error as NSError {
      return error.domain == NSCocoaErrorDomain && error.code == NSFileReadNoSuchFileError
        ? .absent : nil
    }
  }
}

/// Facts read for the current listing, each reusable only while its sidecar stamp still matches.
package struct GridFilterFactCache: Sendable {
  package struct Entry: Sendable {
    let stamp: GridFilterSidecarStamp
    let metadata: GridFilterMetadata
  }

  package struct Loaded: Sendable {
    package let id: AssetRef.ID
    let stamp: GridFilterSidecarStamp?
    package let metadata: GridFilterMetadata

    package init(id: AssetRef.ID, stamp: GridFilterSidecarStamp?, metadata: GridFilterMetadata) {
      self.id = id
      self.stamp = stamp
      self.metadata = metadata
    }
  }

  let entries: [AssetRef.ID: Entry]

  package static let empty = Self(entries: [:])

  package init(entries: [AssetRef.ID: Entry]) {
    self.entries = entries
  }

  package init(loaded: [Loaded]) {
    self.init(
      entries: loaded.reduce(into: [:]) { entries, item in
        guard let stamp = item.stamp else { return }
        entries[item.id] = Entry(stamp: stamp, metadata: item.metadata)
      })
  }

  package func reusableMetadata(for id: AssetRef.ID, stamp: GridFilterSidecarStamp?) -> GridFilterMetadata?
  {
    guard let stamp, let entry = entries[id], entry.stamp == stamp else { return nil }
    return entry.metadata
  }
}
