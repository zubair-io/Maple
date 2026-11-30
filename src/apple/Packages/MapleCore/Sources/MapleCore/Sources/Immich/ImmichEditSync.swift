import Foundation

/// Keeps one photo's local Maple sidecar and its copy in Immich in step.
///
/// Immich has no API to replace a sidecar on a photo it already holds, so the
/// canonical Maple XMP rides in the asset's own metadata under `metadataKey`,
/// next to the rating Maple last sent. A local file is the editor's working
/// copy; it is pulled from Immich when Immich has a newer one and pushed after
/// every save. Rating is mirrored into Immich's own field so Immich shows it.
actor ImmichEditSync {
  static let metadataKey = "app.justmaple.xmp"
  private static let unrated = "none"

  private let client: ImmichClient
  private let assetID: String
  private let sidecarURL: URL
  private let listedRating: Int??
  private var pushedXML: String?
  /// `nil` until Immich's rating is known; `.some(nil)` is a known cleared rating.
  private var pushedRating: Int??
  private var pushTask: Task<Void, Never>?
  private var pushAgain = false
  /// Set when the first pull failed offline: the cached copy may predate an edit made on
  /// another device, so the first push reconciles again instead of overwriting it.
  private var needsReconcile = false
  private var errorSink: (@Sendable (Error) -> Void)?
  private var writer: XMPSidecarStore?

  /// `listedRating` is the rating from the listing that showed this photo, when there was one;
  /// otherwise the photo itself is fetched the first time it has nothing to pull.
  init(client: ImmichClient, assetID: String, sidecarURL: URL, listedRating: Int?? = nil) {
    self.client = client
    self.assetID = assetID
    self.sidecarURL = sidecarURL
    self.listedRating = listedRating
  }

  func onError(_ sink: @escaping @Sendable (Error) -> Void) {
    errorSink = sink
  }

  /// Copies from Immich then go through the editor's writer, so an open editor adopts them.
  func publish(through writer: XMPSidecarStore) {
    self.writer = writer
  }

  // MARK: - Pull

  /// Brings the local file up to date before the editor reads it. A server
  /// that can't be reached leaves a local file as it is; with no local file
  /// the failure is thrown, so the editor never starts from defaults that
  /// would later overwrite the edit saved in Immich.
  func pull() async throws {
    do {
      if try await reconcile() { schedulePush() }
      needsReconcile = false
    } catch {
      report(error)
      if !FileManager.default.fileExists(atPath: sidecarURL.path) { throw error }
      needsReconcile = true
    }
  }

  /// Settles which side holds the newer edit; true when the local copy should be pushed.
  private func reconcile() async throws -> Bool {
    let entry = try await client.metadata(assetID: assetID).first { $0.key == Self.metadataKey }
    let local = try? String(contentsOf: sidecarURL, encoding: .utf8)
    switch (entry?.value["xmp"], local) {
    case (let remote?, nil):
      try await publish(remote)
      try await adoptImmichRating(sentRating: entry.flatMap(Self.sentRating))
      return false
    case (let remote?, let local?) where remote != local:
      guard let updated = entry?.updatedDate, updated > localModificationDate else { return true }
      try await publish(remote)
      try await adoptImmichRating(sentRating: entry.flatMap(Self.sentRating))
      return false
    case (let remote?, _?):
      pushedXML = remote
      try await adoptImmichRating(sentRating: entry.flatMap(Self.sentRating))
      return false
    case (nil, nil):
      try await seedFromImmichRating()
      return false
    case (nil, let local?) where ImmichRating.isSeed(local):
      try await seedFromImmichRating()
      return false
    case (nil, _?):
      return true
    }
  }

  /// Offline is normal for a laptop: the local save stands and the next save retries.
  private func report(_ error: Error) {
    guard !(error is URLError), !(error is CancellationError) else { return }
    errorSink?(error)
  }

  private var localModificationDate: Date {
    (try? sidecarURL.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate)
      ?? .distantPast
  }

  /// `inImmich` is false when the local copy now differs from what Immich holds.
  private func publish(_ xml: String, inImmich: Bool = true) async throws {
    try FileManager.default.createDirectory(
      at: sidecarURL.deletingLastPathComponent(), withIntermediateDirectories: true)
    pushedXML = inImmich ? xml : nil
    if let writer {
      try await writer.publishReplacement(xml)
    } else {
      try XMPSidecarFilePublication.publish(xml, at: sidecarURL, durable: true)
    }
  }

  /// A photo rated in Immich and never edited in Maple gets a sidecar holding
  /// only that rating, like the one Immich itself writes beside a file. The
  /// seed only mirrors Immich, so it is refreshed on every open, never pushed.
  private func seedFromImmichRating() async throws {
    let rating = try await currentImmichRating()
    // A seed whose rating was cleared in Immich is replaced, not deleted: an
    // editor that already shows the old stars has to adopt the cleared ones.
    guard rating != nil || FileManager.default.fileExists(atPath: sidecarURL.path) else { return }
    try await publish(ImmichRating.seedSidecar(rating: rating))
    pushedRating = .some(rating)
  }

  /// A rating changed in Immich after Maple last sent one wins over the local one.
  private func adoptImmichRating(sentRating: Int??) async throws {
    guard let sentRating else { return }
    pushedRating = sentRating
    let current = try await client.asset(id: assetID).exifInfo?.rating
    guard current != sentRating, let xml = try? String(contentsOf: sidecarURL, encoding: .utf8)
    else { return }
    try await publish(ImmichRating.applying(current, to: xml), inImmich: false)
    pushedRating = current
    schedulePush()
  }

  private func currentImmichRating() async throws -> Int? {
    if let listedRating { return listedRating }
    return try await client.asset(id: assetID).exifInfo?.rating
  }

  private static func sentRating(_ entry: ImmichMetadataEntry) -> Int?? {
    guard let text = entry.value["rating"] else { return nil }
    return .some(text == unrated ? nil : Int(text))
  }

  // MARK: - Push

  /// Coalesces a burst of saves into one upload; a save during an upload
  /// queues exactly one more.
  nonisolated func publicationFinished() {
    Task { await schedulePush() }
  }

  func schedulePush() {
    guard pushTask == nil else {
      pushAgain = true
      return
    }
    pushTask = Task { await runPushes() }
  }

  /// Waits for any upload in flight, so a closing editor knows Immich has the last save.
  func drain() async {
    while let task = pushTask { await task.value }
  }

  private func runPushes() async {
    repeat {
      pushAgain = false
      do { try await push() } catch { report(error) }
    } while pushAgain
    pushTask = nil
  }

  private func push() async throws {
    if needsReconcile {
      let pushLocal = try await reconcile()
      needsReconcile = false
      guard pushLocal else { return }
    }
    guard let xml = try? String(contentsOf: sidecarURL, encoding: .utf8), xml != pushedXML else {
      return
    }
    let (_, culling) = try XMPParser.parse(data: Data(xml.utf8))
    let rating = ImmichRating.immich(from: culling)
    // Rating first: metadata saying a rating was sent must never precede Immich holding it.
    if pushedRating != .some(rating) {
      try await client.setRating(assetID: assetID, rating: rating)
      pushedRating = rating
    }
    try await client.setMetadata(
      assetID: assetID, key: Self.metadataKey,
      value: ["xmp": xml, "rating": rating.map(String.init) ?? Self.unrated])
    pushedXML = xml
  }
}

/// Maple's stars and reject flag in Immich's one rating field: 1–5, -1 for reject, nil for none.
enum ImmichRating {
  static func immich(from culling: CullingState) -> Int? {
    if culling.flag == .reject { return -1 }
    return (1...5).contains(culling.stars) ? culling.stars : nil
  }

  static func applying(_ rating: Int?, to culling: CullingState) -> CullingState {
    var updated = culling
    updated.stars = rating.map { (1...5).contains($0) ? $0 : 0 } ?? 0
    updated.flag = rating == -1 ? .reject : (culling.flag == .reject ? .none : culling.flag)
    return updated
  }

  static func applying(_ rating: Int?, to xml: String) throws -> String {
    let (model, culling) = try XMPParser.parse(data: Data(xml.utf8))
    let metadata = XMPParser.parseMetadata(xml)
    let passthrough = XMPParser.parsePassthrough(xml)
    let rated = applying(rating, to: culling)
    return metadata.isEmpty
      ? XMPSerializer.serialize(model: model, culling: rated, passthrough: passthrough)
      : XMPSerializer.serialize(model: model, culling: rated, metadata: metadata, passthrough: passthrough)
  }

  static func isSeed(_ xml: String) -> Bool {
    guard let parsed = try? XMPParser.parse(data: Data(xml.utf8)) else { return false }
    return xml == seedSidecar(rating: immich(from: parsed.1))
  }

  static func seedSidecar(rating: Int?) -> String {
    // Immich reads a reject as xmp:Rating -1; Maple reads it from papp:Flag.
    let attribute =
      switch rating {
      case .none: ""
      case .some(-1): "xmp:Rating=\"-1\" papp:Flag=\"reject\""
      case .some(let stars): "xmp:Rating=\"\(min(max(stars, 1), 5))\""
      }
    return """
      <?xpacket begin="\u{FEFF}" id="W5M0MpCehiHzreSzNTczkc9d"?>
      <x:xmpmeta xmlns:x="adobe:ns:meta/">
        <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
          <rdf:Description rdf:about=""
            xmlns:xmp="http://ns.adobe.com/xap/1.0/"
            xmlns:papp="http://ns.justmaple.app/photo/1.0/"
            \(attribute)/>
        </rdf:RDF>
      </x:xmpmeta>
      <?xpacket end="w"?>

      """
  }
}
