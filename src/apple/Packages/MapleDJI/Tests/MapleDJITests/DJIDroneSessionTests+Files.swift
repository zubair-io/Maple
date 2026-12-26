import XCTest

@testable import MapleDJI

/// Videos and shoots, from the list to the folder.
extension DJIDroneSessionTests {
  private var pieces: Int64 { DJIOriginalTransfer.pieceBytes }

  @discardableResult
  private func addVideo(bytes: Int64) -> DJIVideo {
    let path = "DCIM/DJI_001/DJI_20260309142240_0008_D.MP4"
    let (head, picture) = DJIPretendDrone.mp4(bytes: bytes, picture: Data([1]))
    drone.add(path, .init(head: head, bytes: bytes, date: .now))
    let video = DJIVideo(
      handle: 0x4001_0008, path: path, bytes: bytes, seconds: 65, picture: picture)
    list.videos = [video]
    return video
  }

  private func addShoot() {
    let shots = (1...12).map { number in
      DJIPhoto(
        id: 0x4001_0286, listedBytes: 4000,
        originalPath: String(format: "DCIM/DJI_001/DJI_20260309142250_0286_D_%03d.DNG", number))
    }
    for (number, photo) in shots.enumerated() { drone.add(photo.path, file(20 + number)) }
    list.photos.append(shots[0])
    list.shots = shots
  }

  func testAVideoAndAShootLandWholeAndAreRemembered() async throws {
    addVideo(bytes: 5000)
    addShoot()
    let first = session()
    try await browse(first)
    XCTAssertEqual(first.contents.items.count, 6)
    let wanted = first.contents.items.filter { $0.isVideo || $0.isSeries }
    first.setChosen(wanted, to: true)
    XCTAssertEqual(first.chosenSize.bytes, 5000 + 12 * 4000)
    XCTAssertEqual(first.chosenSize.unmeasured, 0)
    await first.importChosen(into: folder)?.value
    XCTAssertEqual(first.phase, .done)
    XCTAssertEqual(first.copying.copiedFiles, 13)
    XCTAssertTrue(first.result.panoramas.isEmpty, "a shoot is not stitched")
    XCTAssertEqual(first.result.photos.count, 13)
    XCTAssertEqual(
      try originals(in: folder), ["DJI_20260309142240_0008_D.MP4", "DJI_20260309142250_0286_D"])
    XCTAssertEqual(try originals(in: folder.appending(path: "DJI_20260309142250_0286_D")).count, 12)

    let second = session()
    try await browse(second)
    let again = second.contents.items.filter { $0.isVideo || $0.isSeries }
    XCTAssertEqual(again.map { second.standing(of: $0) }, [.imported, .imported])
  }

  func testAVideoCutOffNeedsOnlyTheRestOfItsRoom() async throws {
    addVideo(bytes: pieces + 9000)
    drone.behaviour.dropsAfter = 1
    let first = session()
    try await browse(first)
    first.setChosen(first.contents.items.filter(\.isVideo), to: true)
    await first.importChosen(into: folder)?.value
    XCTAssertEqual(first.phase, .stopped(.wifiDropped))
    XCTAssertTrue(try originals(in: folder).isEmpty)

    drone.behaviour.dropsAfter = .max
    let second = session()
    try await browse(second)
    second.setChosen(second.contents.items.filter(\.isVideo), to: true)
    XCTAssertEqual(second.chosenSize(besides: second.originalsHere(in: folder)).bytes, 9000)
    let video = try XCTUnwrap(second.chosen.first)
    XCTAssertEqual(second.standing(of: video), .unfinished)
    XCTAssertEqual(second.bytesHeld(of: video), pieces)
    await second.importChosen(into: folder)?.value
    XCTAssertEqual(second.phase, .done)
    XCTAssertEqual(drone.downloadedPaths.count, 2)
    XCTAssertEqual(
      try originals(in: root.appending(path: "parts/\(pairing.device.id.uuidString.lowercased())")),
      [])
  }

  func testAVideoNeedsRoomForItselfAndOnePiece() throws {
    let video = addVideo(bytes: pieces * 10)
    let item = DJIImportItem(kind: .video(video), captured: nil)
    let wanted = [(item: item, sources: item.listedSources ?? [])]
    var here = DJIOriginalsHere()
    func shortage(_ folder: Int64, _ parts: Int64, isOneDisk: Bool = true) -> Int64? {
      DJIRoom(folder: folder, parts: parts, isOneDisk: isOneDisk)
        .shortage(for: wanted, besides: here)
    }
    XCTAssertNil(shortage(pieces * 11, pieces * 11))
    XCTAssertEqual(shortage(pieces * 11 - 1, .max), pieces * 11)
    XCTAssertEqual(shortage(.max, pieces * 10), pieces * 11, "it waits on another disk")

    let kept = DJIParts(folder: root.appending(path: "kept"), drone: "a")
    let source = try XCTUnwrap(item.cover)
    try kept.keepOnly([])
    XCTAssertTrue(
      FileManager.default.createFile(atPath: kept.url(of: source, in: item).path, contents: nil))
    let file = try FileHandle(forWritingTo: kept.url(of: source, in: item))
    try file.truncate(atOffset: UInt64(pieces * 9))
    try file.close()
    here.parts = kept
    XCTAssertNil(shortage(pieces * 2, pieces * 2))
    XCTAssertEqual(shortage(pieces * 2, pieces * 2, isOneDisk: false), pieces * 11)
  }

  func testAShootTakesThePlaceOfItsFirstPictureAndStaysChosen() async throws {
    addShoot()
    var mayGoOn = false
    list.beforeEveryFile = { while !mayGoOn { try await Task.sleep(for: .milliseconds(5)) } }
    let session = session()
    session.find()
    session.connect(to: pairing.device)
    try await until("the photos") { session.contents.hasReadPhotos }
    XCTAssertTrue(session.isScanning)
    let lead = try XCTUnwrap(session.contents.items.first { $0.name.hasSuffix("_001") })
    session.toggle(lead)
    mayGoOn = true
    try await until("everything read") { session.contents.isRead }
    XCTAssertEqual(session.chosen.map(\.shots), [12])
    XCTAssertFalse(session.contents.items.contains { $0.id == lead.id })
  }

  func testAnImportedShootIsNotChosenThroughItsFirstPicture() async throws {
    addShoot()
    let first = session()
    try await browse(first)
    first.setChosen(first.contents.items.filter(\.isSeries), to: true)
    await first.importChosen(into: folder)?.value

    var mayGoOn = false
    list.beforeEveryFile = { while !mayGoOn { try await Task.sleep(for: .milliseconds(5)) } }
    let second = session()
    second.find()
    second.connect(to: pairing.device)
    try await until("the photos") { second.contents.hasReadPhotos }
    second.setChosen(second.contents.items.filter { $0.name.hasSuffix("_001") }, to: true)
    XCTAssertEqual(second.chosen.count, 1)
    mayGoOn = true
    try await until("everything read") { second.contents.hasReadEveryFile }
    XCTAssertTrue(second.chosen.isEmpty)
  }

  func testAVideoThatCannotBePutInItsFolderIsKept() async throws {
    addVideo(bytes: 5000)
    let files = FileManager.default
    try files.setAttributes([.posixPermissions: 0o500], ofItemAtPath: folder.path)
    defer { try? files.setAttributes([.posixPermissions: 0o700], ofItemAtPath: folder.path) }
    let session = session()
    try await browse(session)
    session.setChosen(session.contents.items.filter(\.isVideo), to: true)
    await session.importChosen(into: folder)?.value
    guard case .stopped(.failed) = session.phase else { return XCTFail("\(session.phase)") }
    XCTAssertEqual(session.bytesHeld(of: try XCTUnwrap(session.chosen.first)), 5000)
  }

  func testAShootThatGrewIsFinishedInItsOwnFolder() async throws {
    addShoot()
    let all = list.shots
    list.shots = Array(all.prefix(4))
    for photo in all.dropFirst(4) { drone.remove(photo.path) }
    let first = session()
    try await browse(first)
    first.setChosen(first.contents.items.filter(\.isSeries), to: true)
    await first.importChosen(into: folder)?.value
    XCTAssertEqual(first.copying.copiedFiles, 4)

    list.shots = all
    for (number, photo) in all.enumerated() { drone.add(photo.path, file(20 + number)) }
    let second = session()
    try await browse(second)
    let series = try XCTUnwrap(second.contents.items.first(where: \.isSeries))
    XCTAssertEqual(second.standing(of: series), .unfinished)
    second.setChosen([series], to: true)
    await second.importChosen(into: folder)?.value
    XCTAssertEqual(try originals(in: folder), ["DJI_20260309142250_0286_D"])
    XCTAssertEqual(drone.downloadedPaths.count, 12)
  }

  func testARefusedSecondListIsToldAndHidesNothing() async throws {
    list.shotsProblem = DJIListReport(["Reason: refused"])
    let session = session()
    try await browse(session)
    XCTAssertEqual(session.contents.items.count, 4)
    XCTAssertNotNil(session.contents.photoProblem)
    XCTAssertFalse(session.isScanning)
  }

  func testARetryThatFailsDoesNotHoldBackAShootsPicture() async throws {
    addShoot()
    let lead = try XCTUnwrap(list.shots.first)
    for photo in list.shots where photo.id != lead.id { drone.remove(photo.path) }
    list.shots = []
    list.shotsProblem = DJIListReport(["Reason: refused"])
    let session = session()
    try await browse(session)
    session.setChosen(session.contents.items.filter { $0.name.hasSuffix("_001") }, to: true)
    XCTAssertEqual(session.chosen.count, 1)
    XCTAssertNil(session.storageWithUnreadPhotos)

    list.photos = []
    list.problem = DJIListReport(["Reason: lost"])
    session.tryAgain()
    XCTAssertEqual(session.storageWithUnreadPhotos, .internal)
    try await until("the retry failed") {
      session.contents.photoProblem != nil && !session.isScanning
    }
    XCTAssertEqual(session.chosen.count, 1)
    XCTAssertNil(session.storageWithUnreadPhotos)
  }
}
