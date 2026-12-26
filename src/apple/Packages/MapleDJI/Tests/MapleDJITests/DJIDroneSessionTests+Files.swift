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
    await second.importChosen(into: folder)?.value
    XCTAssertEqual(second.phase, .done)
    XCTAssertEqual(drone.downloadedPaths.count, 2)
    XCTAssertEqual(second.chosenSize(besides: second.originalsHere(in: folder)).bytes, 0)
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
    try await until("everything read") { session.contents.scan.isComplete }
    XCTAssertEqual(session.chosen.map(\.shots), [12])
    XCTAssertFalse(session.contents.items.contains { $0.id == lead.id })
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
}
