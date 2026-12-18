import Foundation
import MapleEditModel

/// The grid's order and folding (#6699): the View menu's Sort by, Group by
/// and Size, kept per folder and placed by the shared core.
extension BrowseViewModel {
  public var arrangement: BrowseArrangement {
    arrangements[arrangementKey] ?? .standard
  }

  /// The folder an arrangement is kept for; a source with no folders keeps
  /// one for the whole source.
  var arrangementKey: String {
    currentFolderURL?.path ?? currentSource.map { String(describing: type(of: $0)) } ?? ""
  }

  public func setArrangement(_ newArrangement: BrowseArrangement) {
    guard newArrangement != arrangement else { return }
    arrangements[arrangementKey] = newArrangement
    if let stored = try? JSONEncoder().encode(arrangements) {
      UserDefaults.standard.set(stored, forKey: "browse.arrangements")
    }
  }

  /// Whether placing the photos needs facts only their sidecars hold.
  public var arrangementNeedsFacts: Bool { arrangement.sort == .rating }

  public func toggleSection(_ id: String) {
    foldedSections.formSymmetricDifference([id])
  }

  /// `visible` in grid order, folded into sections. One untitled section
  /// when grouping by nothing. Placed again only when the photos, their
  /// facts or the arrangement change.
  public func arrangedSections(
    _ visible: [AssetRef], sessions: [AssetRef.ID: EditSession]
  ) -> [BrowseSection] {
    let key = memoKey(visible, sessions: sessions)
    if let memo = arrangementMemo, memo.key == key { return memo.sections }
    return arrange(visible, sessions: sessions, key: key).sections
  }

  /// `visible` in the order the grid shows it, folded runs included, for
  /// keyboard movement and range selection.
  public func arrangedOrder(
    _ visible: [AssetRef], sessions: [AssetRef.ID: EditSession]
  ) -> [AssetRef] {
    let key = memoKey(visible, sessions: sessions)
    if let memo = arrangementMemo, memo.key == key { return memo.ordered }
    return arrange(visible, sessions: sessions, key: key).ordered
  }

  /// Live culling only moves photos when sorting by rating or counting
  /// picks, so other arrangements ignore session changes while scrolling.
  private func memoKey(
    _ visible: [AssetRef], sessions: [AssetRef.ID: EditSession]
  ) -> BrowseArrangementMemoKey {
    let readsCulling = arrangement.sort == .rating || gridFilterMetadata.count == assets.count
    return BrowseArrangementMemoKey(
      arrangement: arrangement, query: query, shown: visible.count,
      identity: gridFilterAssetIdentityGeneration, listing: listingGeneration,
      facts: gridFilterFactsRevision, files: listingFileFactsRevision,
      sessions: readsCulling ? Self.cullingSignature(of: sessions) : 0)
  }

  private func arrange(
    _ visible: [AssetRef], sessions: [AssetRef.ID: EditSession], key: BrowseArrangementMemoKey
  ) -> (sections: [BrowseSection], ordered: [AssetRef]) {
    let picksKnown = gridFilterMetadata.count == assets.count
    let facts = visible.map { asset in
      let culling =
        sessions[asset.id].flatMap { $0.hasLoadedSidecar ? $0.culling : nil }
        ?? gridFilterMetadata[asset.id]?.culling
      let file = listingFileFacts[asset.id]
      let captured = asset.captureDate ?? file?.captured
      return BrowseArrangement.Facts(
        name: asset.displayName,
        captured: captured.map { Int64($0.timeIntervalSince1970) },
        day: captured.map(Self.dayKey) ?? "",
        stars: culling?.stars ?? 0,
        bytes: file?.bytes ?? 0,
        changed: file?.changed.map { Int64($0.timeIntervalSince1970) },
        camera: gridFilterMetadata[asset.id]?.camera ?? "",
        pick: culling?.flag == .pick)
    }
    let placed = arrangement.place(facts)
    let ordered = placed.map { $0.order.map { visible[$0] } } ?? visible
    let sections =
      placed?.groups.map { group in
        BrowseSection(
          id: group.key.isEmpty ? "-" : group.key,
          title: sectionTitle(for: group.key),
          detail: Self.sectionDetail(count: group.count, picks: picksKnown ? group.picks : nil),
          assets: Array(ordered[group.start..<group.start + group.count]))
      } ?? []
    let result =
      sections.isEmpty
      ? [BrowseSection(id: "all", title: "", detail: "", assets: ordered)] : sections
    arrangementMemo = (key, result, ordered)
    return (result, ordered)
  }

  private func sectionTitle(for key: String) -> String {
    switch (arrangement.grouping, key.isEmpty) {
    case (.day, true): "No capture date"
    case (.camera, true): "Unknown camera"
    case (.day, false): Self.dayTitle(key)
    default: key
    }
  }

  private static func sectionDetail(count: Int, picks: Int?) -> String {
    let photos = "\(count) \(count == 1 ? "photo" : "photos")"
    guard let picks, picks > 0 else { return photos }
    return "\(photos) · \(picks) \(picks == 1 ? "pick" : "picks")"
  }

  private static let dayKeyFormatter: DateFormatter = {
    let formatter = DateFormatter()
    formatter.calendar = Calendar(identifier: .gregorian)
    formatter.locale = Locale(identifier: "en_US_POSIX")
    formatter.timeZone = TimeZone(identifier: "UTC")
    formatter.dateFormat = "yyyy-MM-dd"
    return formatter
  }()

  /// Capture dates carry the camera's wall-clock time as UTC, so days are
  /// read in UTC to land on the day the photographer saw.
  static func dayKey(_ date: Date) -> String { dayKeyFormatter.string(from: date) }

  private static func dayTitle(_ key: String) -> String {
    guard let date = dayKeyFormatter.date(from: key) else { return key }
    let utc = TimeZone(identifier: "UTC") ?? .current
    let sameYear = Calendar.current.isDate(date, equalTo: Date(), toGranularity: .year)
    let style = Date.FormatStyle(timeZone: utc).weekday(.wide).day().month(.wide)
    return date.formatted(sameYear ? style : style.year())
  }
}

/// What an arrangement's sections depend on, cheap to compare on every redraw.
struct BrowseArrangementMemoKey: Equatable {
  let arrangement: BrowseArrangement
  let query: String
  let shown: Int
  let identity: UInt64
  let listing: UInt64
  let facts: UInt64
  let files: UInt64
  let sessions: Int
}
