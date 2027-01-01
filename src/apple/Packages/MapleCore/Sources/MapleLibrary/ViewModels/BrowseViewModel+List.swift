import Foundation
import MapleEditModel

/// One photo as a row of the Mac List (#6742): the facts its columns show.
/// Metadata-backed values stay `nil` until a prefetch fills them; the
/// List draws the value it has and never reads a file for one.
public struct BrowseListRow: Equatable, Sendable {
  /// The file's name with its extension, as the design's List shows it.
  public let name: String
  /// "RAW + JPEG", "RAW · RAF", "HEIC" or "JPEG".
  public let kind: String
  public let flag: CullFlag
  public let stars: Int
  /// The color label's display name, when the photo has one.
  public let label: String?
  public let edited: Bool
  /// The day the photo's edits last changed, such as "2 Dec", or empty
  /// when it has never been edited.
  public let changed: String
  public let camera: String?
  public let lens: String?
  public let iso: Int?
  public let aperture: Double?
  public let shutter: String?
  public let sizeBytes: Int64?
  public let taken: Date?

  public init(
    name: String, kind: String, flag: CullFlag, stars: Int, label: String? = nil,
    edited: Bool, changed: String, camera: String? = nil, lens: String? = nil,
    iso: Int? = nil, aperture: Double? = nil, shutter: String? = nil,
    sizeBytes: Int64? = nil, taken: Date? = nil
  ) {
    self.name = name
    self.kind = kind
    self.flag = flag
    self.stars = stars
    self.label = label
    self.edited = edited
    self.changed = changed
    self.camera = camera
    self.lens = lens
    self.iso = iso
    self.aperture = aperture
    self.shutter = shutter
    self.sizeBytes = sizeBytes
    self.taken = taken
  }
}

extension BrowseViewModel {
  /// The List's columns for the current folder, or the pre-#6743
  /// defaults when the folder has no saved choice. A stored set is
  /// normalized on read, so a damaged entry still shows a usable List.
  public var listColumns: [BrowseColumn] {
    guard let stored = listColumnsByFolder[arrangementKey] else { return BrowseColumn.defaults }
    return BrowseColumn.normalized(stored)
  }

  /// Keeps `newColumns` for the current folder, as the arrangement save
  /// keeps its choice: normalized, written through to `UserDefaults`
  /// under `browse.listColumns`, and untouched when nothing changed.
  public func setListColumns(_ newColumns: [BrowseColumn]) {
    let normalized = BrowseColumn.normalized(newColumns)
    guard normalized != listColumns else { return }
    listColumnsByFolder[arrangementKey] = normalized
    if let stored = try? JSONEncoder().encode(listColumnsByFolder) {
      UserDefaults.standard.set(stored, forKey: "browse.listColumns")
    }
  }

  /// Adds or removes one column for the current folder, keeping the
  /// result. Name and About are pinned and never toggle off.
  public func toggleListColumn(_ column: BrowseColumn) {
    setListColumns(column.toggled(column, in: listColumns))
  }

  /// Returns the current folder to the pre-#6743 default column set,
  /// persisting the reset through `setListColumns` so an untouched
  /// folder keeps its saved choice.
  public func resetListColumns() {
    setListColumns(BrowseColumn.defaults)
  }

  /// Whether `asset` has a sidecar, from the facts already read.
  public func isEdited(_ asset: AssetRef) -> Bool {
    gridFilterMetadata[asset.id]?.hasEdits == true || listingFileFacts[asset.id]?.changed != nil
  }

  /// `asset`'s row, from the open session's culling when it has one and the
  /// facts already read otherwise; it touches no file, since every visible
  /// row is read on each redraw.
  public func listRow(for asset: AssetRef, sessions: [AssetRef.ID: EditSession]) -> BrowseListRow {
    let session = sessions[asset.id].flatMap { $0.hasLoadedSidecar ? $0 : nil }
    let metadata = gridFilterMetadata[asset.id]
    let culling = session?.culling ?? metadata?.culling ?? CullingState()
    let facts = listingFileFacts[asset.id]
    let changed = facts?.changed
    let exif = listingExif[asset.id]
    return BrowseListRow(
      name: asset.primaryURL?.lastPathComponent ?? asset.displayName,
      kind: Self.kindWord(of: asset),
      flag: culling.flag,
      stars: culling.stars,
      label: culling.colorLabel?.rawValue.capitalized,
      edited: isEdited(asset),
      changed: changed.map(Self.changedDay) ?? "",
      camera: exif?.camera,
      lens: exif?.lens,
      iso: exif?.iso,
      aperture: exif?.aperture,
      shutter: exif?.shutter,
      sizeBytes: facts?.bytes,
      taken: facts?.captured)
  }

  /// Prefetches the EXIF facts the List's Camera, Lens, ISO, Aperture and
  /// Shutter columns show, off the main actor and never from row drawing.
  ///
  /// Only an asset with a primary file and no cached entry is read, so a
  /// second call is a no-op for an asset already loaded and a cached
  /// empty result is not re-read. The caller passes the row's own
  /// `AssetRef` directly, so the read never scans the whole listing.
  /// The read runs in a detached utility task; when it returns, the
  /// result is published only if the task was not cancelled and
  /// `listingGeneration` is unchanged — a folder change clears
  /// `listingExif`, so facts from a previous listing cannot land in
  /// the new one. A visible-column gate is left to the caller, which
  /// knows the current width.
  public func loadListingExif(_ asset: AssetRef) async {
    guard let url = asset.primaryURL, listingExif[asset.id] == nil else { return }
    let generation = listingGeneration
    let exif = await Task.detached(priority: .utility) {
      ListExif.read(from: url)
    }.value
    guard !Task.isCancelled, listingGeneration == generation, listingExif[asset.id] == nil else { return }
    listingExif[asset.id] = exif
  }

  /// Moves when an open photo is rated, flagged or given a sidecar, so the
  /// folder screen knows to read its saved date again.
  public func openPhotosSaveKey(_ sessions: [AssetRef.ID: EditSession]) -> Int {
    Self.cullingSignature(of: sessions)
  }

  /// Reads the open photos' sidecar dates off the main actor, once their
  /// debounced saves have landed, into the facts the List and the tiles show.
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
