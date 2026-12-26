import XCTest

@testable import MapleDJI

@MainActor
private final class PretendPairing: DJIPairing {
  var onDevices: ([DJIDevice]) -> Void = { _ in }
  var onState: (DJIBluetoothState) -> Void = { _ in }
  let device = DJIDevice(id: UUID(), name: "Mavic 4 Pro", strength: -40)
  var failure: DJIFailure?
  var asksForApproval = false
  private(set) var connections = 0

  func scan() {
    onState(.looking)
    onDevices([device])
  }
  func stop() {}
  func connect(_ id: UUID, identity: String, onApproval: (Date) -> Void) async throws
    -> DJICredentials
  {
    connections += 1
    if asksForApproval { onApproval(Date(timeIntervalSinceNow: 60)) }
    if let failure { throw failure }
    return DJICredentials(ssid: "drone", password: "test-only-value")
  }
}

@MainActor
private final class PretendWiFi: DJIWiFi {
  private(set) var isJoined = false
  private(set) var joins = 0
  func join(_ credentials: DJICredentials) async throws {
    joins += 1
    isJoined = true
  }
  func leave() { isJoined = false }
}

@MainActor
private final class PretendList: DJIPhotoList {
  var photos: [DJIPhoto] = []
  func photos(storage: Int, identity: String) async throws -> [DJIPhoto] {
    photos.filter { $0.storage == storage }
  }
  func stop() {}
}

@MainActor
private final class PretendAwake: DJIWakefulness {
  private(set) var expire: (@MainActor () -> Void)?
  func begin(expired: @escaping @MainActor () -> Void) { expire = expired }
  func end() { expire = nil }
}

@MainActor
final class DJIDroneSessionTests: XCTestCase {
  private var root: URL!
  private var folder: URL!
  private var defaults: UserDefaults!
  private var suite = ""
  private let drone = DJIPretendDrone()
  private let pairing = PretendPairing()
  private let wifi = PretendWiFi()
  private let list = PretendList()
  private let awake = PretendAwake()
  private var free: Int64 = 1_000_000_000

  override func setUp() async throws {
    root = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
    folder = root.appending(path: "Drone", directoryHint: .isDirectory)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    suite = UUID().uuidString
    defaults = UserDefaults(suiteName: suite)
    for number in 1...3 {
      let path = String(format: "DCIM/DJI_001/DJI_2026030914223%d_%04d_D.DNG", number, number)
      drone.add(path, file(number))
      list.photos.append(
        DJIPhoto(id: 0x4001_0000 | UInt32(number), listedBytes: 4000, originalPath: path))
    }
    for number in 1...5 {
      drone.add("DCIM/PANORAMA/001_0002/PANO_000\(number).DNG", file(10 + number))
    }
  }

  override func tearDown() async throws {
    try? FileManager.default.removeItem(at: root)
    defaults.removePersistentDomain(forName: suite)
  }

  private func file(_ number: Int) -> DJIPretendDrone.File {
    .init(
      head: DJIPretendDrone.dng(preview: Data([UInt8(number)])), bytes: 4000,
      date: Date(timeIntervalSince1970: 1_773_066_150))
  }

  private func session() -> DJIDroneSession {
    let free = free
    return DJIDroneSession(
      environment: DJIEnvironment(
        pairing: pairing, wifi: wifi, list: list, http: drone, wakefulness: awake,
        freeBytes: { _ in free }, ledgerFolder: root.appending(path: "ledger"),
        defaults: defaults))
  }

  private func until(
    _ what: String, line: UInt = #line, _ condition: () -> Bool
  ) async throws {
    for _ in 0..<2000 {
      if condition() { return }
      try await Task.sleep(for: .milliseconds(5))
    }
    XCTFail("never: \(what)", line: line)
    throw CancellationError()
  }

  private func browse(_ session: DJIDroneSession) async throws {
    session.find()
    session.connect(to: pairing.device)
    try await until("everything read") {
      session.phase == .browsing && session.contents.scan.isComplete
    }
  }

  private func originals(in folder: URL) throws -> [String] {
    try FileManager.default.contentsOfDirectory(atPath: folder.path).sorted()
  }

  func testAWholeImportLandsInTheFolderAndIsRemembered() async throws {
    let first = session()
    first.find()
    XCTAssertFalse(first.isKnown(pairing.device))
    try await browse(first)
    XCTAssertTrue(first.isKnown(pairing.device))
    XCTAssertEqual(first.contents.items.count, 4)
    first.setChosen(first.contents.items, to: true)
    XCTAssertEqual(first.chosenSize.unmeasured, 1)
    try await until("the panorama measured") { first.chosenSize.unmeasured == 0 }
    XCTAssertEqual(first.chosenSize.bytes, 8 * 4000)
    first.importChosen(into: folder)
    try await until("done") { first.phase == .done }

    XCTAssertEqual(first.copying.copiedFiles, 8)
    XCTAssertEqual(first.copying.fraction, 1)
    XCTAssertEqual(first.result.photos.count, 3)
    XCTAssertEqual(first.result.panoramas.map(\.folder.lastPathComponent), ["001_0002"])
    XCTAssertEqual(
      try originals(in: folder.appending(path: "001_0002")),
      (1...5).map { "PANO_000\($0).DNG" })
    XCTAssertEqual(try originals(in: folder).count, 4, "nothing half-made is left behind")
    XCTAssertFalse(wifi.isJoined)
    XCTAssertNil(awake.expire)

    let second = session()
    try await browse(second)
    XCTAssertTrue(second.contents.items.allSatisfy { second.standing(of: $0) == .imported })
    second.setChosen(second.contents.items, to: true)
    XCTAssertTrue(second.selection.isEmpty)
  }

  func testADroppedConnectionStopsAndCarriesOnWithoutCopyingTwice() async throws {
    drone.behaviour.dropsAfter = 5
    let session = session()
    try await browse(session)
    session.setChosen(session.contents.items, to: true)
    session.importChosen(into: folder)
    try await until("stopped") { session.phase == .stopped(.wifiDropped) }
    XCTAssertEqual(session.copying.copiedFiles, 5)
    XCTAssertFalse(wifi.isJoined)
    let panorama = try XCTUnwrap(session.contents.items.first(where: \.isPanorama))
    XCTAssertEqual(session.standing(of: panorama), .unfinished)

    drone.behaviour.dropsAfter = .max
    session.carryOn(into: folder)
    try await until("done") { session.phase == .done }
    XCTAssertEqual(session.copying.copiedFiles, 8)
    XCTAssertEqual(drone.downloadedPaths.count, 8)
    XCTAssertEqual(Set(drone.downloadedPaths).count, 8)
    XCTAssertEqual(pairing.connections, 1, "the Wi-Fi is joined again without pairing again")
    XCTAssertEqual(try originals(in: folder.appending(path: "001_0002")).count, 5)
  }

  func testAnotherSessionFinishesWhatOneLeftAndRepairsAChangedFile() async throws {
    drone.behaviour.dropsAfter = 3
    let first = session()
    try await browse(first)
    let panorama = try XCTUnwrap(first.contents.items.first(where: \.isPanorama))
    first.toggle(panorama)
    first.importChosen(into: folder)
    try await until("stopped") { first.phase == .stopped(.wifiDropped) }
    let home = folder.appending(path: "001_0002")
    try Data("changed".utf8).write(to: home.appending(path: "PANO_0002.DNG"))

    drone.behaviour.dropsAfter = .max
    let second = session()
    try await browse(second)
    second.toggle(panorama)
    second.importChosen(into: folder)
    try await until("done") { second.phase == .done }
    XCTAssertEqual(
      try originals(in: home),
      ["PANO_0001.DNG", "PANO_0002 2.DNG", "PANO_0002.DNG"]
        + (3...5).map { "PANO_000\($0).DNG" },
      "a file someone changed is kept, and the original comes beside it")
  }

  func testAFileAlreadyInTheFolderIsNeverReplaced() async throws {
    let name = "DJI_20260309142231_0001_D.DNG"
    try Data("mine".utf8).write(to: folder.appending(path: name))
    let session = session()
    try await browse(session)
    session.toggle(try XCTUnwrap(session.contents.items.first { $0.name + ".DNG" == name }))
    session.importChosen(into: folder)
    try await until("done") { session.phase == .done }
    XCTAssertEqual(try Data(contentsOf: folder.appending(path: name)), Data("mine".utf8))
    XCTAssertEqual(
      session.result.photos.first?.lastPathComponent, "DJI_20260309142231_0001_D 2.DNG")
  }

  func testTooLittleRoomStopsBeforeAnythingIsCopied() async throws {
    free = 5000
    let session = session()
    try await browse(session)
    session.setChosen(session.contents.items, to: true)
    session.importChosen(into: folder)
    try await until("stopped") { if case .stopped(.failed) = session.phase { true } else { false } }
    XCTAssertEqual(try originals(in: folder), [])
    XCTAssertFalse(wifi.isJoined)
  }

  func testStoppingAndLeavingMapleBothPutTheWiFiBack() async throws {
    drone.behaviour.holdsAfter = 1
    for (expected, stop) in [
      (DJIDroneSession.Stop.byReader, { (session: DJIDroneSession) in session.stopImport() }),
      (.leftMaple, { [awake] _ in awake.expire?() }),
    ] {
      let session = session()
      try await browse(session)
      session.setChosen(session.contents.items, to: true)
      XCTAssertTrue(wifi.isJoined)
      session.importChosen(into: folder)
      try await until("copying") { session.copying.received > 0 }
      stop(session)
      try await until("stopped") { session.phase == .stopped(expected) }
      XCTAssertFalse(wifi.isJoined)
    }
  }

  func testPairingOutcomesEachHaveTheirOwnScreen() async throws {
    let session = session()
    pairing.failure = .encryptedPairing
    session.connect(to: pairing.device)
    try await until("asked to join") { session.phase == .joinYourself }
    session.useJoinedWiFi()
    try await until("browsing") { session.phase == .browsing }
    XCTAssertFalse(session.isOnDroneWiFi, "Maple did not join, so it has nothing to put back")

    pairing.failure = .notApproved
    pairing.asksForApproval = true
    session.connect(to: pairing.device)
    try await until("refused") { session.phase == .notApproved }
    XCTAssertFalse(session.isKnown(pairing.device))

    pairing.failure = .timedOut
    session.connect(to: pairing.device)
    try await until("finding again") { session.findingFailure != nil }
    XCTAssertEqual(session.phase, .finding)
  }
}
