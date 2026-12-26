#if DEBUG
  import Foundation

  @MainActor
  final class DJIPretendPairing: DJIPairing {
    var onDevices: ([DJIDevice]) -> Void = { _ in }
    var onState: (DJIBluetoothState) -> Void = { _ in }
    let device = DJIDevice(id: UUID(), name: "Mavic 4 Pro", strength: -40)
    var failure: DJIFailure?
    var asksForApproval = false
    var waitsForApproval = false
    private(set) var connections = 0
    private(set) var isScanning = false

    func scan() {
      isScanning = true
      onState(.looking)
      onDevices([device])
    }
    func stop() { isScanning = false }
    func connect(_ id: UUID, identity: String, onApproval: (Date) -> Void) async throws
      -> DJICredentials
    {
      connections += 1
      stop()
      defer { stop() }
      if asksForApproval { onApproval(Date(timeIntervalSinceNow: 52)) }
      if waitsForApproval { try await Task.sleep(for: .seconds(3600)) }
      if let failure { throw failure }
      return DJICredentials(ssid: "drone", password: "test-only-value")
    }
  }

  @MainActor
  final class DJIPretendWiFi: DJIWiFi {
    var neverJoins = false
    /// How many more tries fail.
    var refusals = 0
    private(set) var isJoined = false
    private(set) var joins = 0
    func join(_ credentials: DJICredentials) async throws {
      if neverJoins { try await Task.sleep(for: .seconds(3600)) }
      if refusals > 0 {
        refusals -= 1
        throw DJIFailure.message("Could not join.")
      }
      joins += 1
      isJoined = true
    }
    func leave() { isJoined = false }
  }

  @MainActor
  final class DJIPretendList: DJIPhotoList {
    var photos: [DJIPhoto] = []
    var videos: [DJIVideo] = []
    /// What only the list of every file names.
    var shots: [DJIPhoto] = []
    var shotsProblem: DJIListReport?
    var beforeEveryFile: () async throws -> Void = {}
    var panoramas: [DJIListedPanorama] = []
    var problem: DJIListReport?
    var onOpen: () throws -> Void = {}
    var onRead: () -> Void = {}
    func open(identity: String) async throws {
      try onOpen()
      isOpen = true
    }
    func files(storage: Int, mode: DJIListMode, identity: String) async throws -> DJIPhotoListing {
      if mode == .everyFile {
        try await beforeEveryFile()
        return DJIPhotoListing(
          photos: (photos + shots).filter { $0.storage == storage },
          report: shotsProblem ?? DJIListReport(["Reason: none"], isWhole: true))
      }
      onRead()
      return DJIPhotoListing(
        photos: photos.filter { $0.storage == storage },
        videos: videos.filter { $0.storage == storage },
        panoramas: storage == DJIDroneSession.Storage.internal.rawValue ? panoramas : [],
        report: problem ?? DJIListReport(["Reason: none"], isWhole: true))
    }
    private(set) var isOpen = false
    var summary: String { "drone last heard 0 s ago" }
    func stop() { isOpen = false }
  }

  @MainActor
  final class DJIPretendAwake: DJIWakefulness {
    private(set) var expire: (@MainActor () -> Void)?
    func begin(expired: @escaping @MainActor () -> Void) { expire = expired }
    func end() { expire = nil }
  }

  extension DJIDroneSession {
    /// A moment of an import, for the design audit to hold still.
    public enum PretendScene: String, CaseIterable, Sendable {
      case find, approve, wifi, read, manual, choose, unlisted,
        unlistedReading, videos, picked, copying, stopped, unreachable, partly, done
    }

    /// A session brought to `scene` with a drone that is not there. Copies go
    /// into `folder`.
    public static func pretend(_ scene: PretendScene, into folder: URL) async throws
      -> DJIDroneSession
    {
      let drone = DJIPretendDrone()
      let pairing = DJIPretendPairing()
      let wifi = DJIPretendWiFi()
      let list = DJIPretendList()
      list.photos = drone.addHoliday()
      list.videos = drone.addFilms()
      list.shots = drone.addShoot()
      list.panoramas = DJIPretendDrone.holidayPanoramas
      pairing.asksForApproval = scene == .approve
      pairing.waitsForApproval = scene == .approve
      pairing.failure = scene == .manual ? .encryptedPairing : nil
      if scene == .unlisted || scene == .unlistedReading {
        list.photos = []
        list.videos = []
        list.shots = []
        list.panoramas = []
        list.problem = DJIListReport(["Reason: No complete media list arrived."])
      }
      wifi.neverJoins = scene == .wifi
      switch scene {
      case .read: drone.behaviour.holdsScanAfter = 2
      case .unlistedReading: drone.behaviour.holdsScanAfter = 3200
      case .copying: drone.behaviour.holdsAfter = 9
      case .stopped, .unreachable: drone.behaviour.dropsAfter = 9
      case .partly: drone.behaviour.broken = [list.photos[0].path]
      default: break
      }
      let suite = "drone.pretend"
      let defaults = UserDefaults(suiteName: suite) ?? .standard
      defaults.removePersistentDomain(forName: suite)
      let session = DJIDroneSession(
        environment: DJIEnvironment(
          pairing: pairing, wifi: wifi, list: list, http: drone, wakefulness: DJIPretendAwake(),
          freeBytes: { _ in 212_000_000_000 },
          ledgerFolder: URL.temporaryDirectory.appending(path: UUID().uuidString),
          partsFolder: URL.temporaryDirectory.appending(path: UUID().uuidString),
          defaults: defaults))
      session.find()
      guard scene != .find else { return session }
      session.connect(to: pairing.device)
      switch scene {
      case .find: return session
      case .approve:
        try await session.reaches { if case .approving = $0.phase { true } else { false } }
        return session
      case .wifi:
        try await session.reaches { $0.phase == .joining }
        return session
      case .manual:
        try await session.reaches { $0.phase == .joinYourself }
        return session
      case .read, .unlistedReading:
        try await session.reaches {
          $0.contents.scan.checked >= (scene == .read ? 2 : 4000)
        }
        session.markOldestDay()
        return session
      case .choose, .unlisted, .videos, .picked, .copying, .stopped, .unreachable, .partly, .done:
        break
      }
      try await session.reaches { $0.contents.isRead }
      session.markOldestDay()
      let days = DJIDay.days(of: session.contents.items)
      guard ![.choose, .unlisted, .videos].contains(scene) else { return session }
      session.setChosen(days.first?.items ?? [], to: true)
      try await session.reaches { $0.chosenSize.unmeasured == 0 }
      guard scene != .picked else { return session }
      for item in session.chosen { _ = await session.thumbnail(for: item) }
      session.importChosen(into: folder)
      try await session.reaches { session in
        switch session.phase {
        case .copying:
          scene == .copying && session.copying.copiedFiles == 9
            && session.copying.received > 0
        case .stopped, .done: true
        default: false
        }
      }
      drone.behaviour.isGone = false
      if scene == .unreachable {
        wifi.refusals = .max
        pairing.failure = .timedOut
        await session.carryOn(into: folder)?.value
      }
      return session
    }

    private func markOldestDay() {
      for item in DJIDay.days(of: contents.items).last?.items ?? [] {
        ledger.items[item.ledgerKey] = DJILedger.Item(isComplete: true)
      }
    }

    private func reaches(_ goal: (DJIDroneSession) -> Bool) async throws {
      while !goal(self) { try await Task.sleep(for: .milliseconds(20)) }
    }
  }

  extension DJIPretendDrone {
    /// Eight photos and three panoramas over three days. The drone has made
    /// the newest panorama's picture itself.
    fileprivate func addHoliday() -> [DJIPhoto] {
      let photoBytes: Int64 = 41_000_000
      let originalBytes: Int64 = 25_400_000
      let shots = [
        "20260309142233", "20260309141502", "20260309140911", "20260309093044",
        "20260308171230", "20260308165518", "20260228110405", "20260228105930",
      ]
      for (camera, first) in [
        (437, "20260309142600"), (412, "20260309094100"), (398, "20260308170100"),
      ] {
        if camera == 437 {
          let stem = "DJI_001/DJI_\(first)_0437_D"
          let picture = Self.preview(camera + 5, width: 960)
          let file = File(head: picture, bytes: 63_400_000, date: Self.moment(first))
          add("DCIM/\(stem).JPG", file)
          add("MISC/THM/\(stem).SCR", file)
        }
        for original in 1...(camera == 412 ? 9 : 21) {
          add(
            String(format: "DCIM/PANORAMA/001_%04d/PANO_%04d.DNG", camera, original),
            File(
              head: Self.dng(
                preview: original == 1 ? Self.preview(camera) : Data(),
                taken: Self.moment(first)),
              bytes: originalBytes, date: Self.moment(first)))
        }
      }
      return shots.enumerated().map { index, shot in
        let number = shots.count - index
        let path = String(format: "DCIM/DJI_001/DJI_\(shot)_%04d_D.DNG", number)
        add(
          path,
          File(
            head: Self.dng(preview: Self.preview(number)), bytes: photoBytes,
            date: Self.moment(shot)))
        return DJIPhoto(
          id: 0x4001_0000 | UInt32(number), listedBytes: UInt32(photoBytes), originalPath: path)
      }
    }

    /// Three videos on the holiday's second day, and one on its first.
    fileprivate func addFilms() -> [DJIVideo] {
      [
        ("20260308180011", 55, 71), ("20260308174820", 204, 96), ("20260308162907", 12, 24),
        ("20260228111209", 3_725, 118),
      ].enumerated().map { index, film in
        let (shot, seconds, megabytes) = film
        let path = String(format: "DCIM/DJI_001/DJI_\(shot)_%04d_D.MP4", 100 + index)
        let bytes = Int64(megabytes) * 1_000_000
        let (head, picture) = Self.mp4(bytes: bytes, picture: Self.preview(60 + index * 7))
        add(path, File(head: head, bytes: bytes, date: Self.moment(shot)))
        return DJIVideo(
          handle: 0x4001_0064 + UInt32(index), path: path, bytes: bytes, seconds: seconds,
          picture: picture)
      }
    }

    /// An interval shoot of 24 pictures.
    fileprivate func addShoot() -> [DJIPhoto] {
      (1...24).map { number in
        let path = String(format: "DCIM/DJI_001/DJI_20260308171500_0286_D_%03d.DNG", number)
        let bytes: Int64 = 41_000_000
        add(
          path,
          File(
            head: Self.dng(preview: number == 1 ? Self.preview(90) : Data()), bytes: bytes,
            date: Self.moment("20260308171500")))
        return DJIPhoto(id: 0x4001_011e, listedBytes: UInt32(bytes), originalPath: path)
      }
    }

    /// The drone's list names the newest by its picture, the others by where
    /// their originals are.
    fileprivate static var holidayPanoramas: [DJIListedPanorama] {
      let picture = DJIPhoto(
        id: 0x4001_01b5, listedBytes: 63_400_000,
        originalPath: "DCIM/DJI_001/DJI_20260309142600_0437_D.JPG", format: .jpeg)
      return [DJIListedPanorama(finished: picture)]
        + ["0412", "0398"].compactMap {
          DJIListedPanorama(original: "DCIM/PANORAMA/001_\($0)/PANO_0001")
        }
    }

    private static func moment(_ digits: String) -> Date {
      DJIPhoto(id: 0, listedBytes: 0, originalPath: "DCIM/DJI_001/DJI_\(digits)_0001_D.DNG").named
        ?? .distantPast
    }
  }
#endif
