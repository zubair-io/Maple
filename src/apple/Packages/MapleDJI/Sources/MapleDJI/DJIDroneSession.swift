import Foundation
import Observation

/// One visit to a drone: finding it, joining its Wi-Fi, reading what is on it
/// and copying the chosen originals. The screens only show what this holds.
@MainActor
@Observable
public final class DJIDroneSession {
  public enum Phase: Equatable, Sendable {
    case finding
    case pairing
    /// The drone waits until this time for its power button to be held.
    case approving(until: Date)
    case notApproved
    case joining
    /// Bluetooth can't give Maple the Wi-Fi, so the reader joins it.
    case joinYourself
    case browsing
    /// The connection ended while choosing.
    case lost(String)
    case copying
    case stopped(Stop)
    case done
  }

  public enum Stop: Equatable, Sendable {
    case byReader, wifiDropped, leftMaple
    /// Carrying on found no way back to the drone.
    case unreachable
    case failed(String)

    /// For a record that names no picture.
    var kind: String { if case .failed = self { "failed" } else { "\(self)" } }
  }

  /// The drone's three places to keep photos, numbered as it numbers them.
  public enum Storage: Int, CaseIterable, Sendable {
    case microSD = 0
    case `internal` = 1
    case ssd = 2
  }

  public enum Standing: Equatable, Sendable {
    case new, unfinished, imported
  }

  /// What has been read from one storage.
  public struct Contents: Equatable, Sendable {
    /// Newest first.
    public internal(set) var items: [DJIImportItem] = []
    public internal(set) var scan = DJIScanProgress()
    public internal(set) var hasReadPhotos = false
    /// The shoots are whole as well.
    public internal(set) var hasReadEveryFile = false
    public internal(set) var isReadingEveryFile = false
    public internal(set) var listReport: DJIListReport?
    /// What kept the drone's list of photos from being whole.
    public var photoProblem: DJIListReport? { listReport?.isWhole == false ? listReport : nil }
    var hasWholeAlbum = false
    /// The drone named every photo and video, but maybe not every picture of
    /// each shoot.
    public var lacksOnlyShoots: Bool { photoProblem != nil && hasWholeAlbum }
    /// Something is wrong with the list and there is no photo to show.
    public var photosUnavailable: Bool {
      photoProblem != nil && items.allSatisfy(\.isPanorama)
    }
    var isRead: Bool { scan.isComplete && hasReadEveryFile }
    /// The reader stopped the search; what was found stays.
    public internal(set) var isPaused = false
    public internal(set) var failure: String?
  }

  public struct Copying: Equatable, Sendable {
    public internal(set) var items: [DJIImportItem.ID] = []
    public internal(set) var finished: Set<DJIImportItem.ID> = []
    /// What the drone did not send, and was left out for the rest.
    public internal(set) var skipped: Set<DJIImportItem.ID> = []
    /// The item being copied, or the one the copy stopped in.
    public internal(set) var current: DJIImportItem.ID?
    /// The current item's original being copied, counted from 1.
    public internal(set) var original = 0
    public internal(set) var originals = 0
    public internal(set) var received: Int64 = 0
    public internal(set) var fileBytes: Int64 = 0
    public internal(set) var copiedFiles = 0
    public internal(set) var copiedBytes: Int64 = 0
    public internal(set) var totalBytes: Int64 = 0

    /// 0 to 1 over every chosen original.
    public var fraction: Double {
      totalBytes > 0 ? min(1, Double(copiedBytes + received) / Double(totalBytes)) : 0
    }

    /// 0 to 1 over the current item's originals.
    public var currentFraction: Double {
      guard originals > 0 else { return 0 }
      let file = fileBytes > 0 ? min(1, Double(received) / Double(fileBytes)) : 0
      return min(1, (Double(max(original - 1, 0)) + file) / Double(originals))
    }
  }

  /// The originals that landed, for the host to do something with.
  public struct Result: Equatable, Sendable {
    /// Every original but a panorama's.
    public internal(set) var photos: [URL] = []
    public internal(set) var panoramas: [Panorama] = []

    public struct Panorama: Equatable, Sendable {
      public let folder: URL
      public let originals: [URL]
    }
  }

  public internal(set) var phase: Phase = .finding
  public internal(set) var bluetooth: DJIBluetoothState = .starting
  public internal(set) var devices: [DJIDevice] = []
  public internal(set) var drone: DJIDevice?
  /// Why the last try to reach a drone ended, shown while finding again.
  public internal(set) var findingFailure: String?
  public internal(set) var storage = Storage.internal
  public internal(set) var contents = Contents()
  public internal(set) var selection: Set<DJIImportItem.ID> = []
  var heldVideos: [DJIImportItem.ID: Int64] = [:]
  /// What was last chosen to copy, newest first.
  public internal(set) var itemsToCopy: [DJIImportItem] = []
  public internal(set) var copying = Copying()
  public internal(set) var result = Result()
  /// How the last imports ended, for the reader to pass on.
  public internal(set) var importRecord: String?
  /// Goes up with each picture that was read while copying.
  public internal(set) var picturesRead = 0
  /// True while Maple itself put this device on the drone's Wi-Fi.
  public internal(set) var isOnDroneWiFi = false
  var sources: [DJIImportItem.ID: [DJISource]] = [:]
  var ledger = DJILedger()

  @ObservationIgnored let environment: DJIEnvironment
  @ObservationIgnored let library: DJILibrary
  @ObservationIgnored var thumbnails: DJIThumbnails
  @ObservationIgnored var credentials: DJICredentials?
  @ObservationIgnored var read: [Storage: Contents] = [:]
  @ObservationIgnored var connecting: Task<Void, Never>?
  @ObservationIgnored var discovering: Task<Void, Never>?
  @ObservationIgnored var importing: Task<Void, Never>?
  @ObservationIgnored var listing: [DJIImportItem.ID: Task<Void, Never>] = [:]
  @ObservationIgnored var stopReason: Stop?
  @ObservationIgnored let identity: String

  init(environment: DJIEnvironment) {
    self.environment = environment
    library = DJILibrary(http: environment.http)
    thumbnails = DJIThumbnails(http: environment.http)
    let key = "drone.installIdentity"
    identity =
      environment.defaults.string(forKey: key)
      ?? String(UUID().uuidString.lowercased().prefix(32))
    environment.defaults.set(identity, forKey: key)
    environment.pairing.onDevices = { [weak self] in self?.devices = $0 }
    environment.pairing.onState = { [weak self] in self?.bluetooth = $0 }
  }

  #if os(iOS)
    public convenience init() { self.init(environment: .live()) }
  #endif

  public var name: String? { drone?.name }

  /// Maple joins and leaves the drone's Wi-Fi itself; false when the reader
  /// joined it, and so has to leave it too.
  public var joinsForYou: Bool { credentials != nil }

  /// Whether this device has been let in by the drone before.
  public func isKnown(_ device: DJIDevice) -> Bool { known.contains(device.id.uuidString) }

  private var known: [String] {
    get { environment.defaults.stringArray(forKey: "drone.known") ?? [] }
    set { environment.defaults.set(newValue, forKey: "drone.known") }
  }

  public func find() {
    guard !isImporting else { return stopImport() }
    let ending = connecting
    endConnection()
    forgetDrone()
    phase = .finding
    connecting = Task {
      await ending?.value
      guard !Task.isCancelled else { return }
      environment.pairing.scan()
    }
  }

  public func connect(to device: DJIDevice) {
    forgetDrone()
    drone = device
    findingFailure = nil
    phase = .pairing
    reach { try await self.pairAndJoin(device) }
  }

  /// The reader has joined the drone's Wi-Fi in Settings.
  public func useJoinedWiFi() {
    reach { _ = try await self.openList(tries: 1) }
  }

  public func joinYourself() {
    guard !isImporting else { return stopImport() }
    connecting?.cancel()
    environment.pairing.stop()
    credentials = nil
    phase = .joinYourself
  }

  /// Two drones name their folders alike, so nothing of one is kept for the
  /// next.
  private func forgetDrone() {
    drone = nil
    credentials = nil
    read = [:]
    contents = Contents()
    selection = []
    sources = [:]
    itemsToCopy = []
    copying = Copying()
    thumbnails = DJIThumbnails(http: environment.http)
  }

  /// Picks up after the Wi-Fi dropped or Maple left the drone, with what was
  /// read and chosen still there.
  public func reconnect() {
    reach { try await self.rejoin() }
  }

  /// Ends everything and gives the device its own Wi-Fi back.
  public func close() {
    stopReason = .byReader
    importing?.cancel()
    endConnection()
    environment.pairing.stop()
    environment.wakefulness.end()
  }

  private func reach(_ connect: @escaping @MainActor () async throws -> Void) {
    let ending = connecting
    ending?.cancel()
    connecting = Task {
      await ending?.value
      do {
        try Task.checkCancellation()
        try await connect()
        try Task.checkCancellation()
        ledger = store.read()
        phase = .browsing
        discover()
      } catch is CancellationError {} catch {
        guard !Task.isCancelled else { return }
        failToReach(error)
      }
    }
  }

  func rejoin() async throws {
    phase = .joining
    guard let credentials, let drone else {
      // The reader joined the drone's Wi-Fi, and only they can do it again.
      if try await !openList(tries: 1) { try await reachFiles(tries: 2) }
      return
    }
    do { return try await join(credentials) } catch  where Self.canTryAgain(error) {}
    try Task.checkCancellation()
    // A drone that gave up its Wi-Fi is asked for it again. Its Bluetooth is
    // often gone the first time.
    do { return try await pairAndJoin(drone) } catch  where Self.canTryAgain(error) {
      guard phase != .joining else { throw error }
    }
    try Task.checkCancellation()
    try await pairAndJoin(drone)
  }

  /// False for what the reader or the drone decided.
  static func canTryAgain(_ error: any Error) -> Bool {
    switch error as? DJIFailure {
    case .wifiDeclined, .notApproved, .encryptedPairing: false
    default: !(error is CancellationError)
    }
  }

  /// The system's own words for a lost connection help nobody.
  private static func words(for error: any Error) -> String {
    (error as? DJIFailure)?.localizedDescription
      ?? "The drone could not be reached. Switch it on, keep it close and close DJI Fly."
  }

  private func pairAndJoin(_ device: DJIDevice) async throws {
    phase = .pairing
    let credentials = try await environment.pairing.connect(device.id, identity: identity) {
      self.phase = .approving(until: $0)
    }
    try Task.checkCancellation()
    if !isKnown(device) { known.append(device.id.uuidString) }
    self.credentials = credentials
    phase = .joining
    try await join(credentials)
  }

  private func join(_ credentials: DJICredentials) async throws {
    try await environment.wifi.join(credentials)
    if Task.isCancelled {
      environment.wifi.leave()
      throw CancellationError()
    }
    isOnDroneWiFi = true
    if try await !openList(tries: 3) { try await reachFiles() }
  }

  /// False when the list did not open; reading it tries again. More than one
  /// try is for a network that is not up yet.
  func openList(tries: Int) async throws -> Bool {
    for _ in 0..<tries {
      do {
        try await environment.list.open(identity: identity)
        return true
      } catch {
        try Task.checkCancellation()
        // Nothing asks for the list again while importing.
        guard error as? DJIFailure == .noAnswer || isImporting else { return false }
      }
    }
    return false
  }

  /// Joining reports success before the drone's network is up, or even there.
  func reachFiles(tries: Int = 8) async throws {
    for _ in 0..<tries {
      if try await library.answers() { return }
      try await Task.sleep(for: .seconds(1))
    }
    leaveWiFi()
    throw DJIFailure.message(
      joinsForYou
        ? "Could not join the drone\u{2019}s Wi-Fi."
        : "Join the drone\u{2019}s Wi-Fi in Settings first.")
  }

  private func failToReach(_ error: any Error) {
    leaveWiFi()
    environment.pairing.stop()
    switch error as? DJIFailure {
    case .encryptedPairing:
      credentials = nil
      phase = .joinYourself
    case .notApproved: phase = .notApproved
    default:
      if contents.hasReadPhotos || !contents.items.isEmpty {
        phase = .lost(Self.words(for: error))
      } else {
        findingFailure = Self.words(for: error)
        forgetDrone()
        phase = .finding
        environment.pairing.scan()
      }
    }
  }

  func endConnection() {
    connecting?.cancel()
    pauseDiscovery()
    leaveWiFi()
  }

  func leaveWiFi() {
    environment.list.stop()
    environment.wifi.leave()
    isOnDroneWiFi = false
  }

  /// A drone reached without Bluetooth has no identity of its own to go by.
  private var droneKey: String { drone?.id.uuidString.lowercased() ?? "wifi" }
  var store: DJILedgerStore { DJILedgerStore(folder: environment.ledgerFolder, drone: droneKey) }
  var parts: DJIParts { DJIParts(folder: environment.partsFolder, drone: droneKey) }
}
