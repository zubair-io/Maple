import Foundation
import Observation

#if os(iOS)
  import NetworkExtension
#endif

@MainActor
@Observable
public final class DJIConnectionProbe {
  public private(set) var devices: [DJIDevice] = []
  public private(set) var photos: [DJIPhoto] = []
  public private(set) var panoramas: [DJIPanorama] = []
  public private(set) var panorama: DJIPanorama?
  public private(set) var status = "Power on the Mavic 4 Pro, then find the drone."
  public private(set) var failure: String?
  public private(set) var busy = false
  public private(set) var scanning = false
  public private(set) var canBrowse = false
  public var catalogueStorage = 1
  public private(set) var downloaded: DJIOriginalReceipt?
  public private(set) var receivedBytes: Int64 = 0
  public private(set) var expectedBytes: Int64 = 0
  public private(set) var events: [String] = []
  @ObservationIgnored private let bluetooth = DJIBluetooth()
  @ObservationIgnored private var link = DJIDatalink()
  @ObservationIgnored private let transfer = DJIOriginalTransfer()
  @ObservationIgnored private var operation: Task<Void, Never>?
  @ObservationIgnored private var generation = UUID()
  @ObservationIgnored private var joinedSSID: String?
  @ObservationIgnored private let identity: String
  @ObservationIgnored private let directory: URL
  @ObservationIgnored private var catalogueCursor: UInt32?
  @ObservationIgnored private var parentCatalogue: DJICatalogue?

  public init() {
    let defaults = UserDefaults.standard
    let stored = defaults.string(forKey: "djiProbe.installIdentity")
    let identity = stored ?? String(UUID().uuidString.lowercased().prefix(32))
    defaults.set(identity, forKey: "djiProbe.installIdentity")
    self.identity = identity
    directory = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
      .appendingPathComponent("DJI Imports", isDirectory: true)
    bluetooth.onDevices = { [weak self] in self?.devices = $0 }
    bluetooth.onState = { [weak self] in self?.status = $0 }
    bluetooth.log = { [weak self] in self?.record($0) }
    link.log = { [weak self] in self?.record($0) }
    record(
      "Maple DJI probe #5877. Hardware compatibility is unverified. Payloads, credentials and aircraft identities are omitted."
    )
  }

  public func scan() {
    guard !busy else { return }
    failure = nil
    scanning = true
    bluetooth.scan()
    record("Started foreground DJI discovery.")
  }

  public func connect(_ device: DJIDevice) {
    run {
      self.scanning = false
      self.link.stop()
      self.photos = []
      self.status = "Pairing with the drone…"
      let credentials = try await self.bluetooth.connect(device.id, identity: self.identity)
      try Task.checkCancellation()
      try await self.joinWiFi(credentials)
      try await self.openMedia()
    }
  }

  public func joinManual(ssid: String, password: String) {
    run {
      guard !ssid.isEmpty, ssid.utf8.count <= 32, (8...63).contains(password.utf8.count) else {
        throw ProbeFailure.message("Enter the drone's exact Wi-Fi name and WPA passphrase.")
      }
      self.bluetooth.stop()
      self.scanning = false
      try await self.joinWiFi(DJICredentials(ssid: ssid, password: password))
      try await self.openMedia()
    }
  }

  public func useCurrentWiFi() {
    run {
      self.bluetooth.stop()
      self.scanning = false
      try await self.openMedia()
    }
  }

  public func allRawPhotos(storage: Int) async throws -> [DJIPhoto] {
    guard (0...2).contains(storage) else { throw ProbeFailure.message("Invalid drone storage.") }
    guard !busy else { throw ProbeFailure.message("Wait for the connection operation to finish.") }
    busy = true
    let token = generation
    defer { if generation == token { busy = false } }
    if !canBrowse {
      try await link.open(identity: identity)
      guard generation == token else { throw CancellationError() }
      canBrowse = true
    }
    var walk = DJICatalogueWalk(storage: storage)
    for _ in 0..<512 {
      try Task.checkCancellation()
      let page = try await link.catalogue(cursor: walk.cursor)
      guard generation == token else { throw CancellationError() }
      if try walk.accept(page) { return walk.photos }
    }
    throw ProbeFailure.message("The normal photo catalogue exceeded the probe's page limit.")
  }

  public func olderPhotos() {
    guard panorama == nil, let cursor = catalogueCursor else { return }
    run {
      self.status = "Requesting older photos…"
      let page = try await self.link.catalogue(cursor: cursor)
      let seen = Set(self.photos.map(\.id))
      let seenPanoramas = Set(self.panoramas.map(\.id))
      let fresh = page.photos.filter { !seen.contains($0.id) }
      let freshPanoramas = page.panoramas.filter { !seenPanoramas.contains($0.id) }
      self.photos += fresh
      self.panoramas += freshPanoramas
      self.catalogueCursor = page.cursor
      self.status =
        fresh.isEmpty && freshPanoramas.isEmpty
        ? "No older photos or panorama groups returned." : self.catalogueSummary
    }
  }

  public func openPanorama(_ group: DJIPanorama) {
    guard panorama == nil else { return }
    run {
      self.status = "Reading panorama originals…"
      let page = try await self.link.catalogue(cursor: group.id, panoramaChildren: true)
      self.parentCatalogue = DJICatalogue(
        photos: self.photos, panoramas: self.panoramas, cursor: self.catalogueCursor)
      self.panorama = group
      self.photos = page.photos
      self.panoramas = []
      self.status =
        page.photos.isEmpty
        ? "No downloadable source-photo paths returned for this panorama group."
        : "\(page.photos.count) source photos returned (\(page.photos.filter { $0.format == .dng }.count) DNGs)."
    }
  }

  public func closePanorama() {
    guard !busy, let parentCatalogue else { return }
    show(parentCatalogue)
    self.parentCatalogue = nil
    panorama = nil
    status = catalogueSummary
  }

  public func testPanoramaOriginal(_ group: DJIPanorama) {
    run {
      self.status = "Testing transfer of panorama component 1…"
      self.downloaded = nil
      self.receivedBytes = 0
      self.expectedBytes = 0
      let token = self.generation
      let receipt = try await self.link.firstPanoramaSource(group, directory: self.directory) {
        done, total in
        guard self.generation == token else { return }
        self.receivedBytes = done
        self.expectedBytes = total
      }
      try Task.checkCancellation()
      guard self.generation == token else { return }
      self.downloaded = receipt
      self.status =
        receipt.format == .dng
        ? "PANO component returned a DNG: \(receipt.width) × \(receipt.height). RAW component transfer succeeded."
        : "PANO component returned a JPEG: \(receipt.width) × \(receipt.height). This does not prove RAW source access."
      self.record(
        "PANO component format \(receipt.format.rawValue), dimensions \(receipt.width) × \(receipt.height), bytes \(receipt.bytes), SHA-256 \(receipt.sha256)."
      )
    }
  }

  public func download(path: String, storage: Int) {
    downloadOriginal(path: path, storage: storage, format: .dng, listedBytes: nil)
  }

  public func download(_ photo: DJIPhoto) {
    downloadOriginal(
      path: photo.path, storage: photo.storage, format: photo.format, listedBytes: photo.listedBytes
    )
  }

  private func downloadOriginal(
    path: String, storage: Int, format: DJIPhotoFormat, listedBytes: UInt32?
  ) {
    run {
      self.status = "Downloading the original \(format.rawValue)…"
      self.receivedBytes = 0
      self.expectedBytes = 0
      self.downloaded = nil
      let token = self.generation
      let receipt = try await self.transfer.download(
        path: path, storage: storage, directory: self.directory, format: format,
        listedBytes: listedBytes
      ) { [self] done, total in
        guard self.generation == token else { return }
        self.receivedBytes = done
        self.expectedBytes = total
      }
      try Task.checkCancellation()
      self.downloaded = receipt
      self.status =
        "\(format.rawValue) received: \(receipt.width) × \(receipt.height), \(receipt.bytes) bytes."
      self.record(
        "Verified \(format.rawValue) container and dimensions; SHA-256 \(receipt.sha256). Compare with the card/USB original to prove byte identity."
      )
    }
  }

  public func reloadPhotos() {
    run {
      guard (0...2).contains(self.catalogueStorage) else {
        throw ProbeFailure.message("Select a valid aircraft storage device.")
      }
      self.status = "Reading the selected photo catalogue…"
      let page = try await self.link.catalogue(cursor: (UInt32(self.catalogueStorage) << 30) | 1)
      self.show(page)
      self.panorama = nil
      self.parentCatalogue = nil
      self.status = self.catalogueSummary
    }
  }

  public func cancel() {
    generation = UUID()
    operation?.cancel()
    operation = nil
    bluetooth.stop()
    link.stop()
    busy = false
    scanning = false
    canBrowse = false
    status = "Disconnected. Downloaded originals remain in Files."
    #if os(iOS)
      if let joinedSSID {
        NEHotspotConfigurationManager.shared.removeConfiguration(forSSID: joinedSSID)
        self.joinedSSID = nil
      }
    #endif
    record("Disconnected; active transfers cancelled.")
  }

  public func compareOriginal(_ url: URL) {
    guard let downloaded else { return }
    run {
      let scoped = url.startAccessingSecurityScopedResource()
      defer { if scoped { url.stopAccessingSecurityScopedResource() } }
      self.status = "Comparing with the selected SD-card original…"
      let reference = try await self.transfer.inspect(url, format: downloaded.format)
      try Task.checkCancellation()
      guard downloaded.bytes == reference.bytes, downloaded.sha256 == reference.sha256 else {
        throw ProbeFailure.message(
          "The selected reference does not match the downloaded original. Confirm that you selected the same photo."
        )
      }
      self.status = "Byte-for-byte match with the selected original."
      self.record("SD-card reference comparison passed: byte count and SHA-256 match.")
    }
  }

  public func exportDiagnostics() throws -> URL {
    let url = FileManager.default.temporaryDirectory.appendingPathComponent(
      "Maple-DJI-\(UUID().uuidString).txt")
    try events.joined(separator: "\n").write(to: url, atomically: true, encoding: .utf8)
    return url
  }

  private func run(_ action: @escaping @MainActor () async throws -> Void) {
    guard !busy else { return }
    failure = nil
    busy = true
    let token = generation
    operation = Task { [weak self] in
      do { try await action() } catch is CancellationError { return } catch {
        guard let self, self.generation == token else { return }
        // System errors can include SSIDs or URLs. Only our controlled messages enter the report.
        let message =
          (error as? ProbeFailure)?.localizedDescription
          ?? "Connection or transfer failed (\((error as NSError).domain), code \((error as NSError).code))."
        self.failure = message
        self.status = "Test stopped. See the diagnostic message."
        self.record(message)
      }
      guard let self, self.generation == token else { return }
      self.busy = false
      self.operation = nil
    }
  }

  private func openMedia() async throws {
    link.stop()
    let next = DJIDatalink()
    next.log = { [weak self] in self?.record($0) }
    link = next
    canBrowse = false
    photos = []
    panoramas = []
    panorama = nil
    parentCatalogue = nil
    catalogueCursor = nil
    status = "Opening the drone's media session…"
    try await link.open(identity: identity)
    canBrowse = true
    status = "Reading the drone's photo catalogue…"
    show(try await link.catalogue(cursor: (UInt32(catalogueStorage) << 30) | 1))
    status = catalogueSummary
  }

  private var catalogueSummary: String {
    "\(photos.count) DNG candidates and \(panoramas.count) panorama groups."
  }

  private func show(_ catalogue: DJICatalogue) {
    photos = catalogue.photos
    panoramas = catalogue.panoramas
    catalogueCursor = catalogue.cursor
  }

  private func joinWiFi(_ credentials: DJICredentials) async throws {
    status = "Approve joining the drone's Wi-Fi…"
    #if os(iOS)
      let configuration = NEHotspotConfiguration(
        ssid: credentials.ssid, passphrase: credentials.password, isWEP: false)
      configuration.joinOnce = true
      do { try await NEHotspotConfigurationManager.shared.apply(configuration) } catch {
        guard (error as NSError).domain == NEHotspotConfigurationErrorDomain,
          (error as NSError).code == NEHotspotConfigurationError.alreadyAssociated.rawValue
        else { throw error }
      }
      joinedSSID = credentials.ssid
      if Task.isCancelled {
        NEHotspotConfigurationManager.shared.removeConfiguration(forSSID: credentials.ssid)
        joinedSSID = nil
        throw CancellationError()
      }
      record("Wi-Fi configuration accepted. UDP/HTTP connectivity must still be established.")
    #else
      throw ProbeFailure.message(
        "Join the drone's Wi-Fi in macOS Settings, then use the current-network action.")
    #endif
  }

  private func record(_ text: String) {
    let timestamp = ISO8601DateFormatter().string(from: Date())
    events = Array((events + ["\(timestamp) \(text)"]).suffix(1500))
  }
}
