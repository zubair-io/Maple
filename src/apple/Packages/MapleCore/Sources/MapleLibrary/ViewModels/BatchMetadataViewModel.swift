// BatchMetadataViewModel.swift — view model for the Batch Metadata sheet.
// Holds a snapshot of the selected assets, detects mixed values across the
// selection, and applies only the user-touched fields back to each sidecar.
// (Spec 2026-06-26-batch-metadata-editor-design.md, ticket #1629 / epic #1575.)
//
// Non-destructive contract: originals never touched; sidecars updated via
// XMPSidecarStore.update(model:culling:metadata:) with existing model/culling
// preserved and only touched metadata fields overwritten.

import Foundation

// MARK: - BatchMetadataViewModel

/// Observable view model for the Batch Metadata sheet.
///
/// Lifecycle:
/// 1. Init with the current selection snapshot + session map.
/// 2. Call `loadExistingMetadata()` to populate `commonMetadata` and `mixedFields`.
/// 3. User edits fields → writes into `touchedMetadata`.
/// 4. Call `apply()` to flush touched fields to each asset's sidecar.
@MainActor
@Observable
public final class BatchMetadataViewModel: Identifiable {

  /// The selection as it was when the sheet opened, without the photos the
  /// user left out because they could not be read.
  public private(set) var assets: [AssetRef]

  /// Existing edit sessions, used to read the current model + culling when
  /// available — avoids a separate sidecar load for open images.
  public let sessions: [AssetRef.ID: EditSession]

  /// Fields where the selection has heterogeneous values (mixed-value).
  public private(set) var mixedFields: Set<MetadataFieldKey> = []

  /// Shared value for fields where all assets agree; nil fields are either
  /// truly nil on all assets OR mixed.
  public private(set) var commonMetadata: XmpMetadata = XmpMetadata()

  /// The keyword set shared by every asset when they all agree: the agreed list
  /// when non-empty, `[]` when all assets agree on no keywords, and `nil` only
  /// when the selection is mixed (keywords differ across assets).
  public private(set) var commonKeywords: [String]? = nil

  /// The star rating shared by all assets when they agree; nil when mixed OR
  /// when all assets have 0 stars (no rating explicitly set).
  public private(set) var commonStars: Int? = nil

  /// The flag shared by all assets when they agree (even `.none`); nil only
  /// when the selection is mixed (flags differ across assets).
  public private(set) var commonFlag: CullFlag? = nil

  /// The hidden status shared by all assets when they agree; nil only
  /// when the selection is mixed.
  public private(set) var commonHidden: Bool? = nil

  /// The color label shared by all assets when they agree; nil when the
  /// selection is mixed OR when every asset agrees on "no label". The two
  /// cases are distinguished by `mixedFields.contains(.colorLabel)` —
  /// same shape as `commonStars`, where nil covers both "mixed" and
  /// "everyone is at the unset default".
  public private(set) var commonColorLabel: ColorLabel? = nil

  /// The fields the user has explicitly touched in this editing session.
  public var touchedMetadata: TouchedMetadata = TouchedMetadata()

  /// True while `loadExistingMetadata()` is running.
  public private(set) var isLoading: Bool = false

  /// Photos whose metadata could not be read, so the form cannot show their
  /// values. Reading again or leaving them out empties it.
  public private(set) var unread: [BatchMetadataFailure] = []

  /// True while a write is running.
  public private(set) var isApplying: Bool = false

  /// The photos the last write left unchanged; `retryFailed()` writes them.
  public private(set) var failed: [BatchMetadataFailure] = []

  /// Set to non-nil after apply() if some assets failed.
  public private(set) var applyError: ApplyError? = nil

  /// Errors returned from `apply()` if writing any asset fails.
  public enum ApplyError: Error {
    /// Some writes succeeded, some failed. Already-written sidecars are
    /// NOT rolled back (per spec: partial failure reported per-asset).
    case partialFailure([(AssetRef, Error)])
  }

  /// Reported for a photo that is neither local nor the host's, rather than
  /// silently leaving it unchanged (#4709).
  public struct UnsupportedSourceError: LocalizedError {
    public let assetName: String
    public var errorDescription: String? {
      "\(assetName) isn't stored locally, so its metadata can't be batch-edited here."
    }
  }

  private let photoKitSidecarRoot: URL?
  private let host: BatchMetadataHost?

  public init(
    assets: [AssetRef], sessions: [AssetRef.ID: EditSession],
    host: BatchMetadataHost? = nil, photoKitSidecarRoot: URL? = nil
  ) {
    self.assets = assets
    self.sessions = sessions
    self.host = host
    self.photoKitSidecarRoot = photoKitSidecarRoot
  }

  /// Clear the apply error (called by the alert dismissal binding).
  public func clearApplyError() {
    applyError = nil
  }

  // MARK: - Load existing metadata

  /// Read the existing metadata from each asset's sidecar (or default) and
  /// compute commonMetadata + mixedFields. Call it before showing the form,
  /// and again to retry the photos in `unread`.
  public func loadExistingMetadata() async {
    isLoading = true
    defer { isLoading = false }

    var loadedTriples: [(XmpMetadata, [String], CullingState)] = []
    var failures: [BatchMetadataFailure] = []
    for (asset, result) in await readAll() {
      switch result {
      case .success(var values):
        // An open photo's rating or keywords may not be saved yet.
        if let session = sessions[asset.id], session.hasLoadedSidecar,
          session.hasUnconfirmedSidecarUpdate, Self.editsPrimary(session)
        {
          values = (values.0, session.culling.keywords, session.culling)
        }
        loadedTriples.append(values)
      case .failure(let error):
        failures.append(BatchMetadataFailure(asset: asset, error: error))
      }
    }
    unread = failures

    guard !loadedTriples.isEmpty else { return }

    let metadatas = loadedTriples.map(\.0)
    let keywordSets = loadedTriples.map(\.1)
    let cullingSets = loadedTriples.map(\.2)

    let (common, mixed) = BatchMetadataViewModel.detectMixed(
      metadatas: metadatas,
      keywordSets: keywordSets,
      cullingSets: cullingSets
    )
    commonMetadata = common
    commonKeywords = mixed.contains(.keywords) ? nil : keywordSets.first

    let firstStars = cullingSets.first?.stars ?? 0
    commonStars = mixed.contains(.rating) ? nil : (firstStars > 0 ? firstStars : nil)

    let firstFlag = cullingSets.first?.flag ?? .none
    commonFlag = mixed.contains(.flag) ? nil : firstFlag

    // No `?? false` coercion: `hidden` is itself tri-state (nil = never
    // explicitly touched), and when every set agrees (not mixed) the
    // shared value — nil included — IS the common value.
    let firstHidden = cullingSets.first?.hidden
    commonHidden = mixed.contains(.hidden) ? nil : firstHidden

    let firstColorLabel = cullingSets.first?.colorLabel
    commonColorLabel = mixed.contains(.colorLabel) ? nil : firstColorLabel

    mixedFields = mixed
  }

  /// How many photos are read at once: a server's photos share its few
  /// connections, and one that waits too long for its turn would time out.
  nonisolated private static let concurrentReads = 8

  private typealias ReadResult = Result<(XmpMetadata, [String], CullingState), any Error>

  private func readAll() async -> [(AssetRef, ReadResult)] {
    let root = photoKitSidecarRoot
    let host = self.host
    let assets = self.assets
    return await withTaskGroup(of: (Int, ReadResult).self) { group in
      func read(_ index: Int) {
        let asset = assets[index]
        group.addTask {
          do {
            return (
              index,
              .success(
                try await Self.readMetadataAndKeywords(
                  for: asset, host: host, photoKitSidecarRoot: root))
            )
          } catch { return (index, .failure(error)) }
        }
      }
      var next = min(Self.concurrentReads, assets.count)
      for index in 0..<next { read(index) }
      var results: [(Int, ReadResult)] = []
      while let result = await group.next() {
        results.append(result)
        if next < assets.count {
          read(next)
          next += 1
        }
      }
      return results.sorted { $0.0 < $1.0 }.map { (assets[$0.0], $0.1) }
    }
  }

  /// Edit only the photos that could be read. The ones left out are not
  /// changed.
  public func leaveOutUnread() {
    let left = Set(unread.map(\.id))
    assets.removeAll { left.contains($0.id) }
    unread = []
  }

  // MARK: - Apply

  /// Write touched fields back to each asset's sidecar.
  /// Non-destructive: reads the existing model+culling+metadata per asset,
  /// merges in only touched fields, writes the merged result.
  public func apply() async throws {
    try await apply(to: assets)
  }

  /// Write the touched fields to the photos the last write left unchanged.
  public func retryFailed() async throws {
    try await apply(to: failed.map(\.asset))
  }

  private func apply(to photos: [AssetRef]) async throws {
    guard !isApplying else { return }
    isApplying = true
    defer { isApplying = false }

    let hosted = host.map { host in photos.filter(host.handles) } ?? []
    var errors: [AssetRef.ID: any Error] = [:]
    if let host, !hosted.isEmpty { errors = await applyThroughHost(hosted, host: host) }
    let hostedIDs = Set(hosted.map(\.id))
    for asset in photos where !hostedIDs.contains(asset.id) {
      do {
        try await applyToAsset(asset)
      } catch {
        errors[asset.id] = error
      }
    }

    failed = photos.compactMap { asset in
      errors[asset.id].map { BatchMetadataFailure(asset: asset, error: $0) }
    }
    if !failed.isEmpty {
      let err = ApplyError.partialFailure(failed.map { ($0.asset, $0.error) })
      applyError = err
      throw err
    }
  }

  // MARK: - Private helpers

  /// Read the IPTC/EXIF metadata block and full CullingState (keywords, stars,
  /// flag) from the asset's sidecar.  `nonisolated` so the TaskGroup disk reads
  /// run off the main actor without round-tripping back for each asset.
  nonisolated private static func readMetadataAndKeywords(
    for asset: AssetRef, host: BatchMetadataHost?, photoKitSidecarRoot: URL?
  ) async throws -> (XmpMetadata, [String], CullingState) {
    let xml: String
    if let host, host.handles(asset) {
      guard let contents = try await host.readSidecar(asset) else {
        return (XmpMetadata(), [], CullingState())
      }
      xml = contents
    } else if let url = asset.primaryURL {
      let sidecarURL = SidecarPath.sidecarURL(for: url)
      guard FileManager.default.fileExists(atPath: sidecarURL.path) else {
        return (XmpMetadata(), [], CullingState())
      }
      xml = try String(contentsOf: sidecarURL, encoding: .utf8)
    } else if asset.thumbnailProvenance == .photoKit, let id = asset.stableID,
      let contents = try await makePhotoKitStore(id: id, root: photoKitSidecarRoot)
        .readWorkflowXML()
    {
      xml = contents
    } else {
      return (XmpMetadata(), [], CullingState())
    }
    let meta = XMPParser.parseMetadata(xml)
    // Parse culling for keywords, stars, and flag.
    let culling = try XMPParser.parse(xml).1
    return (meta, culling.keywords, culling)
  }

  private func applyToAsset(_ asset: AssetRef) async throws {
    if asset.thumbnailProvenance == .photoKit, let id = asset.stableID {
      try await applyToPhotoKit(asset, id: id)
      return
    }
    guard let url = asset.primaryURL else {
      throw UnsupportedSourceError(assetName: asset.displayName)
    }

    try BatchMetadataSource.requireAvailable(asset)
    // Video gets metadata-only XMP; keywords remain out of M5 scope.
    if SidecarPath.isVideo(url) {
      let store = XMPSidecarStore(rawURL: url)
      let merged = try await mergedMetadata(from: store)
      try await store.writeMetadataOnly(merged)
      return
    }

    guard let session = sessions[asset.id] else {
      try await applyToPrimary(XMPSidecarStore(rawURL: url))
      return
    }
    // A live session's state is only trusted once its sidecar has loaded (#4708).
    await session.loadSidecar()
    guard session.hasLoadedSidecar else {
      try Task.checkCancellation()
      throw session.sidecarNotLoadedError
    }
    // Batch metadata targets Primary even when another variant is selected.
    guard Self.editsPrimary(session),
      let store = session.sidecarStore as? XMPSidecarStore
    else {
      try await applyToPrimary(Self.primaryStore(of: session, fallback: url))
      return
    }
    try await applyLive(store, session: session) {
      try await self.applyToPrimary(Self.primaryStore(of: session, fallback: url))
    }
  }

  /// Ordered with every other culling edit on this session, and the live culling re-read
  /// after the waits so an edit that landed meanwhile is kept. Settling and queued culling
  /// edits suspend, so the session may have left Primary: the culling edit is skipped then
  /// and the fallback applies the batch to Primary itself.
  private func applyLive<Store: AdoptionSettlingStore>(
    _ store: Store, session: EditSession, fallback: () async throws -> Void
  ) async throws {
    await session.settleSidecarAdoption(from: store)
    let touched = touchedMetadata
    try await session.setCulling {
      guard Self.editsPrimary(session), session.sidecarStore === store else { return }
      Self.applyTouchedCulling(touched, to: &$0)
    }
    await session.sidecarUpdateTask?.value
    await session.settleSidecarAdoption(from: store)
    guard Self.editsPrimary(session), session.sidecarStore === store else {
      try await fallback()
      return
    }
    var merged = XMPParser.parseMetadata(try await store.unsettledSidecarXML() ?? "")
    Self.applyTouched(touchedMetadata, into: &merged)
    try await store.writeConfirmed(
      model: session.model, culling: session.culling, metadata: merged)
  }

  static func editsPrimary(_ session: EditSession) -> Bool {
    session.workflow.selectedVariantId == WorkflowContract.primaryVariantID
  }

  private static func primaryStore(of session: EditSession, fallback url: URL) -> XMPSidecarStore {
    (session.primarySidecarStore as? XMPSidecarStore) ?? XMPSidecarStore(rawURL: url)
  }

  private nonisolated static func makePhotoKitStore(
    id: String, root: URL?
  ) throws -> PhotoKitSidecarStore {
    if let root {
      return PhotoKitSidecarStore(phassetLocalId: id, sidecarRoot: root)
    }
    return try PhotoKitSidecarStore(phassetLocalId: id)
  }

  private func applyToPhotoKit(_ asset: AssetRef, id: String) async throws {
    guard let session = sessions[asset.id] else {
      let store = try Self.makePhotoKitStore(id: id, root: photoKitSidecarRoot)
      var merged = XMPParser.parseMetadata(try await store.readWorkflowXML() ?? "")
      Self.applyTouched(touchedMetadata, into: &merged)
      try await applyToPhotoKitPrimary(store, metadata: merged)
      return
    }
    await session.loadSidecar()
    guard session.hasLoadedSidecar else {
      try Task.checkCancellation()
      throw session.sidecarNotLoadedError
    }
    let livePhotoKitStore = session.sidecarStore as? PhotoKitSidecarStore
    let reboundPrimaryStore = session.sidecarStore as? XMPSidecarStore
    let applyToSessionPrimary = { [self] in
      await session.sidecarUpdateTask?.value
      let primary =
        try (session.primarySidecarStore as? PhotoKitSidecarStore)
        ?? Self.makePhotoKitStore(id: id, root: photoKitSidecarRoot)
      var current = XMPParser.parseMetadata(try await primary.readWorkflowXML() ?? "")
      Self.applyTouched(touchedMetadata, into: &current)
      try await applyToPhotoKitPrimary(primary, metadata: current)
    }
    guard Self.editsPrimary(session), session.primarySidecarStore is PhotoKitSidecarStore,
      livePhotoKitStore != nil || reboundPrimaryStore != nil
    else {
      try await applyToSessionPrimary()
      return
    }
    if let livePhotoKitStore {
      try await applyLive(livePhotoKitStore, session: session, fallback: applyToSessionPrimary)
    } else if let reboundPrimaryStore {
      try await applyLive(reboundPrimaryStore, session: session, fallback: applyToSessionPrimary)
    }
  }

  private func applyToPhotoKitPrimary(
    _ store: PhotoKitSidecarStore, metadata: XmpMetadata
  ) async throws {
    // A live session may use a different Primary store or have just
    // flushed edits. Re-read its develop/culling state before publication.
    let (model, culling) = try await store.loadIfPresent() ?? (.default, CullingState())
    await store.update(
      model: model, culling: applyingTouchedCulling(to: culling), metadata: metadata)
    try await store.writeConfirmed(
      model: model, culling: applyingTouchedCulling(to: culling))
  }

  /// A sidecar that exists but can't be read fails this asset; it is never
  /// replaced with defaults.
  private func applyToPrimary(_ store: XMPSidecarStore) async throws {
    let (model, culling) = try await store.loadIfPresent() ?? (.default, CullingState())
    let metadata = try await mergedMetadata(from: store)
    await store.update(
      model: model, culling: applyingTouchedCulling(to: culling), metadata: metadata)
    try await store.writeConfirmed(
      model: model, culling: applyingTouchedCulling(to: culling))
  }

  private func mergedMetadata(from store: XMPSidecarStore) async throws -> XmpMetadata {
    let xml = try await store.readWorkflowXML() ?? ""
    var merged = XMPParser.parseMetadata(xml)
    Self.applyTouched(touchedMetadata, into: &merged)
    return merged
  }

  private func applyingTouchedCulling(to base: CullingState) -> CullingState {
    var culling = base
    Self.applyTouchedCulling(touchedMetadata, to: &culling)
    return culling
  }

  static func applyTouchedCulling(_ t: TouchedMetadata, to culling: inout CullingState) {
    culling = CullingState(
      stars: t.stars.map { min(max($0, 0), 5) } ?? culling.stars,
      flag: t.flag ?? culling.flag,
      keywords: t.keywords.map { $0 ?? [] } ?? culling.keywords,
      hidden: t.hidden ?? culling.hidden,
      colorLabel: t.colorLabel ?? culling.colorLabel)
  }

  private static func applyTouched(_ t: TouchedMetadata, into merged: inout XmpMetadata) {
    if let v = t.gpsLatitude { merged.gpsLatitude = v }
    if let v = t.gpsLongitude { merged.gpsLongitude = v }
    if let v = t.gpsAltitude { merged.gpsAltitude = v }
    if let v = t.dateTimeOriginal { merged.dateTimeOriginal = v.isEmpty ? nil : v }
    if let v = t.timeZone { merged.timeZone = v.isEmpty ? nil : v }
    if let v = t.sublocation { merged.sublocation = v.isEmpty ? nil : v }
    if let v = t.city { merged.city = v.isEmpty ? nil : v }
    if let v = t.state { merged.state = v.isEmpty ? nil : v }
    if let v = t.country { merged.country = v.isEmpty ? nil : v }
    if let v = t.countryCode { merged.countryCode = v.isEmpty ? nil : v }
    if let v = t.title { merged.title = v.isEmpty ? nil : v }
    if let v = t.caption { merged.caption = v.isEmpty ? nil : v }
    if let v = t.headline { merged.headline = v.isEmpty ? nil : v }
    if let v = t.instructions { merged.instructions = v.isEmpty ? nil : v }
    if let v = t.creator { merged.creator = v.isEmpty ? nil : v }
    if let v = t.creatorJobTitle { merged.creatorJobTitle = v.isEmpty ? nil : v }
    if let v = t.copyrightNotice { merged.copyrightNotice = v.isEmpty ? nil : v }
    if let v = t.copyrightStatus { merged.copyrightStatus = v }
    if let v = t.usageTerms { merged.usageTerms = v.isEmpty ? nil : v }
    if let v = t.credit { merged.credit = v.isEmpty ? nil : v }
    if let v = t.source { merged.source = v.isEmpty ? nil : v }
  }
}
