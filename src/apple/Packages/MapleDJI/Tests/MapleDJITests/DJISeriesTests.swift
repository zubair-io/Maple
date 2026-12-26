import XCTest

@testable import MapleDJI

final class DJISeriesTests: XCTestCase {
  private let drone = DJIPretendDrone()

  private func shot(_ number: Int, of shoot: Int = 286, second: Int = 33) -> DJIPhoto {
    DJIPhoto(
      id: 0x4001_0000 | UInt32(shoot), listedBytes: 190,
      originalPath: String(
        format: "DCIM/DJI_001/DJI_202603091422%02d_%04d_D_%03d.JPG", second, shoot, number),
      format: .jpeg)
  }

  private let single = DJIPhoto(
    id: 0x4001_0001, listedBytes: 190,
    originalPath: "DCIM/DJI_001/DJI_20260309142233_0001_D.DNG")

  private func add(_ photos: [DJIPhoto]) {
    for photo in photos {
      drone.add(photo.path, .init(head: DJIPretendDrone.dng(), bytes: 190, date: .now))
    }
  }

  private func read(_ album: DJIPhotoListing, _ every: DJIPhotoListing) async throws -> (
    first: [DJIImportItem], whole: [DJIImportItem], report: DJIListReport?
  ) {
    var first: [DJIImportItem] = []
    var whole: [DJIImportItem] = []
    var report: DJIListReport?
    let events = DJILibrary(http: drone).discover(
      storage: 1, photos: { album }, everyFile: { every })
    for try await event in events {
      if case .photos(let items, _) = event { first = items }
      if case .everyFile(let items, let told) = event {
        whole = items
        report = told
        break
      }
    }
    return (first, whole, report)
  }

  func testPicturesOfOneShootAreOneItemInTheOrderTheyWereTaken() throws {
    let shots = [10, 2, 1].map { shot($0, second: 30 + $0) }
    let (photos, series) = DJISeries.sort([shots[0], single, shots[1], shots[2], shot(1, of: 9)])
    XCTAssertEqual(photos, [single, shot(1, of: 9)], "one picture alone is a photo")
    XCTAssertEqual(series.map(\.photos), [[shots[2], shots[1], shots[0]]])
    XCTAssertEqual(series.first?.name, "DJI_20260309142231_0286_D")
    XCTAssertNil(DJISeries.place(of: single.path))
  }

  func testTheListOfEveryFileMakesAShootWhole() async throws {
    let shots = (1...30).map { shot($0) }
    add([single] + shots)
    let found = try await read(
      DJIPhotoListing(photos: [single, shots[0]]), DJIPhotoListing(photos: [single] + shots))
    XCTAssertEqual(found.first.map(\.shots), [nil, nil])
    XCTAssertEqual(found.whole.compactMap(\.shots), [30])
    XCTAssertEqual(found.whole.count, 2)
    XCTAssertEqual(found.report?.isWhole, true)
  }

  func testAShootIsFollowedByNameWhenTheDroneListsOnlyItsFirst() async throws {
    let shots = (1...19).map { shot($0) }
    add(shots)
    let refused = DJIPhotoListing(photos: [], report: DJIListReport(["Reason: refused"]))
    let found = try await read(DJIPhotoListing(photos: [shots[0]]), refused)
    XCTAssertEqual(found.whole.compactMap(\.shots), [19])
    XCTAssertEqual(found.report?.isWhole, false)
    XCTAssertTrue(found.report?.details.contains("Every file:\nReason: refused") == true)
  }

  func testAShootOfMoreThanAThousandCountsEachPictureOnce() async throws {
    let shots = (1...1005).map { shot($0) }
    add(shots)
    let found = try await read(DJIPhotoListing(photos: [shots[0]]), DJIPhotoListing(photos: shots))
    XCTAssertEqual(found.whole.compactMap(\.shots), [1005])
  }

  func testAShotKeptTwiceAndAPanoramasPictureAreNotAddedAgain() async throws {
    let finished = DJIPhoto(
      id: 0x4001_0437, listedBytes: 1,
      originalPath: "DCIM/DJI_001/DJI_20260309142600_0437_D.JPG", format: .jpeg)
    let jpeg = DJIPhoto(
      id: single.handle, listedBytes: 1,
      originalPath: single.path.replacingOccurrences(of: ".DNG", with: ".JPG"), format: .jpeg)
    add([single])
    let found = try await read(
      DJIPhotoListing(photos: [single], panoramas: [DJIListedPanorama(finished: finished)]),
      DJIPhotoListing(photos: [jpeg, single, finished]))
    XCTAssertEqual(found.whole.map(\.id), [single.id])
  }

  private func numbered(_ number: Int, at time: String) -> DJIPhoto {
    DJIPhoto(
      id: 0x4001_0000 | UInt32(number), listedBytes: 190,
      originalPath: String(
        format: "DCIM/DJI_001/DJI_20261025\(time)_%04d_D.DNG", number))
  }

  /// As a Mavic 4 Pro names them: its album has the last of each bracket.
  func testABracketWithANumberForEachShotIsOneShoot() async throws {
    let single = numbered(482, at: "164514")
    let first = (484...487).map { numbered($0, at: "164723") } + [numbered(488, at: "164724")]
    let second = (489...493).map { numbered($0, at: "172505") }
    let album = [single, first[4], second[4]]
    add([single] + first + second)
    let found = try await read(
      DJIPhotoListing(photos: album), DJIPhotoListing(photos: [single] + first + second))
    XCTAssertEqual(found.first.map(\.shots), [nil, nil, nil])
    XCTAssertEqual(found.whole.count, 3)
    let shoots = found.whole.filter(\.isSeries)
    XCTAssertEqual(
      Set(shoots.map { $0.listedSources?.map(\.path) }), [first.map(\.path), second.map(\.path)])
    XCTAssertEqual(shoots.first?.name.contains("_D"), true)
  }

  func testPicturesFarFromAnyOtherStayPhotos() {
    let lead = numbered(20, at: "164724")
    XCTAssertEqual(
      DJISeries.runs(
        leads: [lead], others: [numbered(19, at: "150000"), numbered(12, at: "164724")]),
      [])
    let after = (21...23).map { numbered($0, at: "16472\($0 - 16)") }
    XCTAssertEqual(
      DJISeries.runs(leads: [lead], others: after).map(\.photos), [[lead] + after])
  }

  func testAPhotoTakenJustBeforeAShootIsNotPartOfIt() {
    let test = numbered(10, at: "164700")
    let shoot = (11...14).map { numbered($0, at: "1647\($0 * 10 - 95)") }
    XCTAssertEqual(
      DJISeries.runs(leads: [test, shoot[3]], others: Array(shoot.prefix(3))).map(\.photos),
      [shoot])
  }

  func testAShortAlbumMakesNoShoots() async throws {
    let shots = (1...3).map { numbered($0, at: "164724") }
    add(shots)
    let found = try await read(
      DJIPhotoListing(photos: [shots[2]], report: DJIListReport(["Reason: lost"])),
      DJIPhotoListing(photos: shots))
    XCTAssertEqual(found.whole.map(\.shots), [nil, nil, nil])
  }

  func testARefusedSecondListLeavesTheFirstAsItWas() async throws {
    add([single])
    let refused = DJIPhotoListing(photos: [], report: DJIListReport(["Reason: refused"]))
    let found = try await read(DJIPhotoListing(photos: [single]), refused)
    XCTAssertEqual(found.whole, found.first)
  }
}
