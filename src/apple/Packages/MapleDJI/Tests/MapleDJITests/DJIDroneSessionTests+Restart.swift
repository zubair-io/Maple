import XCTest

@testable import MapleDJI

/// An import that ended early, and the way back into it.
extension DJIDroneSessionTests {
  private var path: (Int) -> String {
    { String(format: "DCIM/DJI_001/DJI_2026030914223%d_%04d_D.DNG", $0, $0) }
  }

  private func startPhotos() async throws -> DJIDroneSession {
    let session = session()
    try await browse(session)
    session.setChosen(session.contents.items.filter { !$0.isPanorama }, to: true)
    return session
  }

  func testAFileThatNeverComesHoldsUpNothingElse() async throws {
    drone.behaviour.broken = [path(3)]
    let session = try await startPhotos()
    await session.importChosen(into: folder)?.value
    XCTAssertEqual(session.phase, .done)
    XCTAssertEqual(session.copying.copiedFiles, 2)
    XCTAssertEqual(session.copying.skipped.count, 1)
    XCTAssertEqual(session.leftToCopy, 1)
    XCTAssertEqual(session.importRecord?.contains("left an item out"), true)
    XCTAssertEqual(session.importRecord?.contains("DJI_"), false, "it names no picture")

    drone.behaviour.broken = []
    await session.carryOn(into: folder)?.value
    XCTAssertEqual(session.phase, .done)
    XCTAssertEqual(session.leftToCopy, 0)
    XCTAssertTrue(session.copying.skipped.isEmpty)
    XCTAssertEqual(try originals(in: folder).count, 3)
  }

  func testAFileThatDoesNotComeWholeIsAskedForInParts() async throws {
    drone.behaviour.needsParts = [path(3)]
    let session = try await startPhotos()
    await session.importChosen(into: folder)?.value
    XCTAssertEqual(session.phase, .done)
    XCTAssertEqual(session.leftToCopy, 0)
    XCTAssertEqual(try originals(in: folder).count, 3)
  }

  func testNothingThatComesIsAStopAndNotAFinishedImport() async throws {
    drone.behaviour.broken = [path(1), path(2), path(3)]
    let session = try await startPhotos()
    await session.importChosen(into: folder)?.value
    guard case .stopped(.failed) = session.phase else { return XCTFail("\(session.phase)") }
    XCTAssertEqual(session.importRecord?.contains("ended failed"), true)
    XCTAssertEqual(session.importRecord?.contains("DJI_"), false, "it names no picture")
  }

  func testCarryingOnComesBackToADroneThatWasOutOfReach() async throws {
    drone.behaviour.dropsAfter = 1
    let session = try await startPhotos()
    await session.importChosen(into: folder)?.value
    XCTAssertEqual(session.phase, .stopped(.wifiDropped))
    XCTAssertFalse(list.isOpen)
    XCTAssertEqual(session.importRecord?.contains("while copying, 1 files here"), true)

    wifi.refusals = 9
    pairing.failure = .timedOut
    await session.carryOn(into: folder)?.value
    XCTAssertEqual(session.phase, .stopped(.unreachable))
    XCTAssertEqual(session.copying.copiedFiles, 1, "what is here is still counted")
    XCTAssertEqual(session.leftToCopy, 2)

    wifi.refusals = 1
    pairing.failure = nil
    drone.behaviour.dropsAfter = .max
    await session.carryOn(into: folder)?.value
    XCTAssertEqual(session.phase, .done)
    XCTAssertEqual(session.leftToCopy, 0)
    XCTAssertEqual(
      drone.downloadedPaths, [path(3), path(1), path(2)], "what it ended in goes last")
  }

  func testADroneJoinedByHandIsCarriedOnOnceItsWiFiIsBack() async throws {
    drone.behaviour.dropsAfter = 1
    let session = session()
    session.joinYourself()
    session.useJoinedWiFi()
    try await until("everything read") { session.phase == .browsing && session.contents.isRead }
    session.setChosen(session.contents.items.filter { !$0.isPanorama }, to: true)
    await session.importChosen(into: folder)?.value
    XCTAssertEqual(session.phase, .stopped(.wifiDropped))

    list.onOpen = { throw DJIFailure.noAnswer }
    await session.carryOn(into: folder)?.value
    XCTAssertEqual(session.phase, .stopped(.unreachable))

    list.onOpen = {}
    drone.behaviour.dropsAfter = .max
    drone.behaviour.holdsAfter = 0
    let copying = session.carryOn(into: folder)
    try await until("a part of a file") { session.copying.received > 0 }
    XCTAssertTrue(list.isOpen)
    session.stopImport()
    await copying?.value
    drone.behaviour.holdsAfter = .max
    await session.carryOn(into: folder)?.value
    XCTAssertEqual(session.phase, .done)
    XCTAssertEqual(session.leftToCopy, 0)
    XCTAssertEqual(pairing.connections, 0)
  }

  func testAnImportStoppedByHandCanBeTakenUpAfterKeepingWhatIsHere() async throws {
    drone.behaviour.holdsAfter = 1
    let session = try await startPhotos()
    let copying = session.importChosen(into: folder)
    try await until("one file") { session.copying.copiedFiles == 1 }
    XCTAssertTrue(list.isOpen, "the drone hears from this device while files are copied")
    session.stopImport()
    await copying?.value
    XCTAssertEqual(session.phase, .stopped(.byReader))
    session.keepWhatIsHere()
    XCTAssertEqual(session.leftToCopy, 2)
    XCTAssertEqual(session.chosen.count, 2, "the others are still chosen")

    drone.behaviour.holdsAfter = .max
    await session.carryOn(into: folder)?.value
    XCTAssertEqual(session.leftToCopy, 0)
    XCTAssertEqual(try originals(in: folder).count, 3)
    XCTAssertNil(session.carryOn(into: folder), "nothing is left")
  }

  private func addPictures() {
    for number in 1...3 {
      drone.add(
        path(number),
        .init(
          head: DJIPretendDrone.dng(preview: DJIPretendDrone.preview(number)), bytes: 90_000,
          date: .now))
    }
  }

  func testPicturesNeverOnScreenAreThereOnceTheImportStops() async throws {
    addPictures()
    drone.behaviour.dropsAfter = 0
    let session = try await startPhotos()
    let chosen = session.chosen
    await session.importChosen(into: folder)?.value
    XCTAssertEqual(session.phase, .stopped(.wifiDropped))
    XCTAssertEqual(session.picturesRead, 3)
    for item in chosen {
      let picture = await session.thumbnail(for: item)
      XCTAssertNotNil(picture)
    }
  }

  func testAPictureComesFromTheCopyOrASecondTry() async throws {
    addPictures()
    let session = try await startPhotos()
    let item = try XCTUnwrap(session.chosen.first)
    let copy = root.appending(path: "copy.DNG")
    try DJIPretendDrone.dng(preview: DJIPretendDrone.preview(5)).write(to: copy)
    let pictures = DJIThumbnails(http: drone)
    await pictures.readCopy(copy, of: item)
    let known = await pictures.known(item)
    XCTAssertNotNil(known)

    drone.behaviour.isGone = true
    async let picture = session.thumbnail(for: item)
    try await Task.sleep(for: .milliseconds(200))
    drone.behaviour.isGone = false
    let second = await picture
    XCTAssertNotNil(second)
  }

  func testAShootWhoseShotsWereImportedOneByOneIsInMaple() async throws {
    let session = try await startPhotos()
    let photos = list.photos
    let shoot = DJIImportItem(kind: .series(DJISeries(photos: photos)), captured: photos[0].named)
    XCTAssertEqual(session.standing(of: shoot), .new)
    session.selection = Set(session.chosen.prefix(1).map(\.id))
    await session.importChosen(into: folder)?.value
    XCTAssertEqual(session.standing(of: shoot), .unfinished)

    let second = try await startPhotos()
    await second.importChosen(into: folder)?.value
    XCTAssertEqual(second.standing(of: shoot), .imported)
  }

  func testAPanoramaThatCannotBeReadHoldsUpNothingElse() async throws {
    let session = session()
    try await browse(session)
    for number in 1...5 { drone.remove("DCIM/PANORAMA/001_0002/PANO_000\(number).DNG") }
    session.setChosen(session.contents.items, to: true)
    await session.importChosen(into: folder)?.value
    XCTAssertEqual(session.phase, .done)
    XCTAssertEqual(session.copying.copiedFiles, 3)
    XCTAssertEqual(session.leftToCopy, 1)
  }

  func testAnotherDeviceAtTheDronesAddressIsALostConnection() async throws {
    let session = try await startPhotos()
    for number in 1...3 { drone.remove(path(number)) }
    await session.importChosen(into: folder)?.value
    XCTAssertEqual(session.phase, .stopped(.wifiDropped))
    XCTAssertTrue(session.copying.skipped.isEmpty)
  }
}
