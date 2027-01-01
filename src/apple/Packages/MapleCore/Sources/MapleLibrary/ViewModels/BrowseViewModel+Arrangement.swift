import Foundation
import MapleEditModel

/// The grid's order and folding (#6699): the More menu's Sort by, Group by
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

  /// A paged Photos library keeps its own date order: arranging it would
  /// reshuffle the grid as each page arrives.
  public var arrangesGrid: Bool { pagedPhotoKitSource == nil }

  /// Whether placing the photos needs their capture dates.
  public var arrangementNeedsDates: Bool {
    arrangesGrid && (arrangement.sort == .captured || arrangement.grouping == .day)
  }

  /// Whether every photo's own shape can be read: one with no local file
  /// (an SMB share's) is drawn square, so it needs the fill or fit choice.
  public var knowsShapes: Bool { arrangesGrid && !assets.contains { $0.primaryURL == nil } }

  /// Whether placing the photos, or the List's About column, needs facts
  /// only their sidecars hold.
  public var arrangementNeedsFacts: Bool {
    arrangesGrid
      && (arrangement.sort == .rating || arrangement.grouping == .camera || listsOnMac)
  }

  /// Only the Mac shows the List; elsewhere a stored List is a grid.
  private var listsOnMac: Bool {
    #if os(macOS)
      arrangement.layout == .list
    #else
      false
    #endif
  }

  public func toggleSection(_ id: String) {
    foldedSections.formSymmetricDifference([id])
  }

  /// `visible` in grid order, folded into sections, each counting its
  /// picks once every photo's flag is known. One untitled section when
  /// grouping by nothing or not arranging.
  public func arrangedSections(
    _ visible: [AssetRef], sessions: [AssetRef.ID: EditSession]
  ) -> [BrowseSection] {
    guard arrangesGrid else {
      return [BrowseSection(id: "all", title: "", detail: "", assets: visible)]
    }
    let placed = placement(visible, sessions: sessions)
    guard gridFilterMetadata.count == assets.count || listingCullingRead, placed.sections.count > 1
    else {
      return placed.sections
    }
    let culling = Self.cullingSignature(of: sessions)
    if let memo = pickedSectionsMemo, memo.placement == placed.key, memo.culling == culling {
      return memo.sections
    }
    let picked = placed.sections.map { section in
      let picks = section.assets.count { self.culling(of: $0, sessions: sessions)?.flag == .pick }
      return BrowseSection(
        id: section.id, title: section.title,
        detail: Self.sectionDetail(count: section.assets.count, picks: picks),
        assets: section.assets, day: section.day, picks: picks)
    }
    pickedSectionsMemo = (placed.key, culling, picked)
    return picked
  }

  /// `visible` in the order the grid shows it, for keyboard movement and
  /// range selection; folded sections are left out unless asked for, as
  /// the full-image filmstrip does.
  public func arrangedOrder(
    _ visible: [AssetRef], sessions: [AssetRef.ID: EditSession], includingFolded: Bool = false
  ) -> [AssetRef] {
    guard arrangesGrid else { return visible }
    let placed = placement(visible, sessions: sessions)
    guard !includingFolded, !foldedSections.isEmpty else { return placed.ordered }
    return placed.sections.filter { !foldedSections.contains($0.id) }.flatMap(\.assets)
  }

  private func placement(
    _ visible: [AssetRef], sessions: [AssetRef.ID: EditSession]
  ) -> (key: BrowseArrangementMemoKey, sections: [BrowseSection], ordered: [AssetRef]) {
    let key = memoKey(visible, sessions: sessions)
    if let memo = arrangementMemo, memo.key == key { return memo }
    let placed = arrange(visible, sessions: sessions)
    arrangementMemo = (key, placed.sections, placed.ordered)
    return (key, placed.sections, placed.ordered)
  }

  /// Live culling only moves photos when sorting by rating, so other
  /// arrangements ignore rating and flag keystrokes.
  func memoKey(
    _ visible: [AssetRef], sessions: [AssetRef.ID: EditSession]
  ) -> BrowseArrangementMemoKey {
    BrowseArrangementMemoKey(
      arrangement: arrangement, query: query, shown: visible,
      identity: gridFilterAssetIdentityGeneration, listing: listingGeneration,
      facts: gridFilterFactsRevision, files: listingFileFactsRevision,
      sessions: arrangement.sort == .rating ? Self.cullingSignature(of: sessions) : 0)
  }

  private func culling(of asset: AssetRef, sessions: [AssetRef.ID: EditSession]) -> CullingState? {
    sessions[asset.id].flatMap { $0.hasLoadedSidecar ? $0.culling : nil }
      ?? gridFilterMetadata[asset.id]?.culling ?? listingFileFacts[asset.id]?.culling
  }

  private func arrange(
    _ visible: [AssetRef], sessions: [AssetRef.ID: EditSession]
  ) -> (sections: [BrowseSection], ordered: [AssetRef]) {
    let facts = visible.map { asset in
      let file = listingFileFacts[asset.id]
      let captured = asset.captureDate ?? file?.captured
      return BrowseArrangement.Facts(
        name: asset.displayName,
        captured: captured.map { Int64($0.timeIntervalSince1970) },
        day: captured.map(Self.dayKey) ?? "",
        stars: culling(of: asset, sessions: sessions)?.stars ?? 0,
        bytes: file?.bytes ?? 0,
        changed: file?.changed.map { Int64($0.timeIntervalSince1970) },
        camera: gridFilterMetadata[asset.id]?.camera ?? "")
    }
    let placed = arrangement.place(facts)
    let ordered = placed.map { $0.order.map { visible[$0] } } ?? visible
    let sections =
      placed?.groups.map { group in
        BrowseSection(
          id: group.key.isEmpty ? "-" : group.key,
          title: sectionTitle(for: group.key),
          detail: Self.sectionDetail(count: group.count, picks: 0),
          assets: Array(ordered[group.start..<group.start + group.count]),
          day: arrangement.grouping == .day ? Self.dayName(group.key) : nil)
      } ?? []
    let result =
      sections.isEmpty
      ? [BrowseSection(id: "all", title: "", detail: "", assets: ordered)] : sections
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

  private static func sectionDetail(count: Int, picks: Int) -> String {
    let photos = "\(count) \(count == 1 ? "photo" : "photos")"
    guard picks > 0 else { return photos }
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

  /// "sat 7" and "March", as the gutter beside a day's photos names it.
  private static func dayName(_ key: String) -> BrowseDayName {
    guard let date = dayKeyFormatter.date(from: key) else {
      return BrowseDayName(day: "No date", month: "")
    }
    let utc = TimeZone(identifier: "UTC") ?? .current
    let style = Date.FormatStyle(timeZone: utc)
    let weekday = date.formatted(style.weekday(.abbreviated)).lowercased()
    return BrowseDayName(
      day: "\(weekday) \(date.formatted(style.day()))", month: date.formatted(style.month(.wide)))
  }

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
  /// The photos themselves: a grid on its way out can still ask with the old list.
  let shown: [AssetRef]
  let identity: UInt64
  let listing: UInt64
  let facts: UInt64
  let files: UInt64
  let sessions: Int
}
