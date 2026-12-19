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
  /// `asset`'s row, from the open session's culling and edits when it has
  /// one and the facts already read otherwise. Every visible row is read
  /// on each redraw, so it reads no file beyond an open photo's sidecar.
  public func listRow(for asset: AssetRef, sessions: [AssetRef.ID: EditSession]) -> BrowseListRow {
    let session = sessions[asset.id].flatMap { $0.hasLoadedSidecar ? $0 : nil }
    let metadata = gridFilterMetadata[asset.id]
    let culling = session?.culling ?? metadata?.culling ?? CullingState()
    return BrowseListRow(
      name: asset.primaryURL?.lastPathComponent ?? asset.displayName,
      kind: Self.kindWord(of: asset),
      flag: culling.flag,
      stars: culling.stars,
      edited: (metadata?.hasEdits ?? false) || sessions[asset.id]?.asset.hasEdits == true
        || listingFileFacts[asset.id]?.changed != nil,
      changed: listingFileFacts[asset.id]?.changed.map(Self.changedDay) ?? "")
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
