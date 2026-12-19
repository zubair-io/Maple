import Foundation
import MapleEditModel

/// One photo as a row of the Mac List (#6742): the facts its columns show.
public struct BrowseListRow: Equatable, Sendable {
  /// The file's name with its extension, as the design's List shows it.
  public let name: String
  /// "RAW + JPEG", "RAW · RAF", "HEIC" or "JPEG".
  public let kind: String
  public let flag: CullFlag
  public let stars: Int
  public let edited: Bool
  /// The day the photo's edits last changed, such as "2 Dec", or empty
  /// when it has never been edited.
  public let changed: String
}

extension BrowseViewModel {
  /// `asset`'s row, from the open session's culling when it has one and the
  /// facts already read otherwise; it touches no file, since every visible
  /// row is read on each redraw.
  public func listRow(for asset: AssetRef, sessions: [AssetRef.ID: EditSession]) -> BrowseListRow {
    let session = sessions[asset.id].flatMap { $0.hasLoadedSidecar ? $0 : nil }
    let metadata = gridFilterMetadata[asset.id]
    let culling = session?.culling ?? metadata?.culling ?? CullingState()
    let changed = listingFileFacts[asset.id]?.changed
    return BrowseListRow(
      name: asset.primaryURL?.lastPathComponent ?? asset.displayName,
      kind: Self.kindWord(of: asset),
      flag: culling.flag,
      stars: culling.stars,
      edited: (metadata?.hasEdits ?? false) || changed != nil,
      changed: changed.map(Self.changedDay) ?? "")
  }

  /// Moves when an open photo is rated, flagged or given a sidecar, so the
  /// List knows to read its saved date again.
  public func openPhotosSaveKey(_ sessions: [AssetRef.ID: EditSession]) -> Int {
    Self.cullingSignature(of: sessions)
  }

  /// Reads the open photos' sidecar dates off the main actor, once their
  /// debounced saves have landed, into the facts the List shows.
  public func refreshChangedDates(of ids: some Sequence<AssetRef.ID>) async {
    let open = Set(ids)
    let targets = assets.filter { open.contains($0.id) && listingFileFacts[$0.id] != nil }
    guard !targets.isEmpty else { return }
    let dates = await Task.detached(priority: .utility) {
      targets.map { asset in (asset.id, Self.sidecarModified(of: asset)) }
    }.value
    guard !Task.isCancelled else { return }
    let changes = dates.filter { listingFileFacts[$0.0]?.changed != $0.1 }
    guard !changes.isEmpty else { return }
    listingFileFacts.merge(
      changes.compactMap { id, date in listingFileFacts[id].map { (id, $0.changed(date)) } },
      uniquingKeysWith: { _, new in new })
  }

  nonisolated private static func sidecarModified(of asset: AssetRef) -> Date? {
    guard let sidecar = asset.sidecarURL else { return nil }
    return (try? FileManager.default.attributesOfItem(atPath: sidecar.path))?[.modificationDate]
      as? Date
  }

  static func kindWord(of asset: AssetRef) -> String {
    let ext = (asset.hintExtension ?? (asset.displayName as NSString).pathExtension).uppercased()
    if asset.stack != nil { return "RAW + JPEG" }
    if asset.isRaw { return ext.isEmpty ? "RAW" : "RAW · \(ext)" }
    return switch ext {
    case "HEIC", "HEIF": "HEIC"
    case "JPG", "JPEG": "JPEG"
    default: ext
    }
  }

  private static func changedDay(_ date: Date) -> String {
    let sameYear = Calendar.current.isDate(date, equalTo: Date(), toGranularity: .year)
    let style = Date.FormatStyle().day().month(.abbreviated)
    return date.formatted(sameYear ? style : style.year())
  }
}
