import CryptoKit
import XCTest

@testable import MapleDJI

final class DJIVideoTests: XCTestCase {
  private let drone = DJIPretendDrone()
  private let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
  private let path = "DCIM/DJI_001/DJI_20260309142233_0001_D.MP4"
  private let bytes = DJIOriginalTransfer.pieceBytes * 2 + 1000
  private var partial: URL { folder.appending(path: "part") }

  override func tearDown() { try? FileManager.default.removeItem(at: folder) }

  private func add(bytes: Int64? = nil) -> Range<Int64> {
    let (head, picture) = DJIPretendDrone.mp4(
      bytes: bytes ?? self.bytes, picture: DJIPretendDrone.preview(4))
    drone.add(path, .init(head: head, bytes: bytes ?? self.bytes, date: .now))
    return picture
  }

  private func fetch(listed: Int64? = nil) async throws -> DJIOriginalReceipt {
    try await DJIOriginalTransfer(http: drone).fetchInPieces(
      DJISource(path: path, bytes: listed ?? bytes), storage: 1, partial: partial
    ) { _ in }
  }

  func testAVideoComesInPiecesAndGoesOnWhereItStopped() async throws {
    let (start, _) = DJIPretendDrone.mp4(bytes: bytes, picture: Data())
    var whole = start + Data(count: Int(bytes) - start.count)
    for piece in 0..<3 {
      whole[Int(DJIOriginalTransfer.pieceBytes) * piece + 500] = UInt8(piece + 1)
    }
    drone.add(path, .init(head: whole, bytes: bytes, date: .now))
    drone.behaviour.dropsAfter = 1
    do {
      _ = try await fetch()
      XCTFail("the Wi-Fi dropped")
    } catch { XCTAssertEqual(error as? DJIFailure, .connectionLost) }
    XCTAssertEqual(drone.downloadedPaths.count, 1)
    drone.behaviour.dropsAfter = .max
    let receipt = try await fetch()
    XCTAssertEqual(drone.downloadedPaths.count, 3, "the first piece is not asked for again")
    XCTAssertEqual(receipt.bytes, bytes)
    XCTAssertEqual(receipt.url, partial)
    XCTAssertEqual(
      receipt.sha256, SHA256.hash(data: whole).map { String(format: "%02x", $0) }.joined())
  }

  func testAServerWithoutPartsAndAWrongListedSizeBothGiveTheWholeFile() async throws {
    _ = add()
    for listed in [bytes - 7, bytes + 7] {
      let receipt = try await fetch(listed: listed)
      XCTAssertEqual(receipt.bytes, bytes)
      try FileManager.default.removeItem(at: partial)
    }
    drone.behaviour.sendsParts = false
    let receipt = try await fetch()
    XCTAssertEqual(receipt.bytes, bytes)
  }

  func testWhatIsHereIsKeptWhenTheListGivesTheWrongSize() async throws {
    _ = add()
    drone.behaviour.dropsAfter = 1
    _ = try? await fetch(listed: 1000)
    drone.behaviour.dropsAfter = .max
    let left = drone.downloadedPaths.count
    let receipt = try await fetch(listed: 1000)
    XCTAssertEqual(receipt.bytes, bytes)
    XCTAssertEqual(drone.downloadedPaths.count - left, 2, "the first of three pieces was here")

    let again = try await fetch(listed: bytes * 2)
    XCTAssertEqual(again.sha256, receipt.sha256)
    XCTAssertEqual(drone.downloadedPaths.count - left, 2, "nothing was left to ask for")
  }

  func testAFileThatIsNoWholeVideoIsNotKept() async throws {
    drone.add(path, .init(head: DJIPretendDrone.dng(), bytes: bytes, date: .now))
    do {
      _ = try await fetch()
      XCTFail("not a video")
    } catch { XCTAssertTrue(error is DJIFailure) }
    XCTAssertFalse(FileManager.default.fileExists(atPath: partial.path))
  }

  func testAVideoIsWholeWithItsIndexAndPicturesWhateverFollows() throws {
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let (head, _) = DJIPretendDrone.mp4(bytes: 200, picture: Data())
    let whole = head + Data(count: 200 - head.count)
    let url = folder.appending(path: "a.MP4")
    for good in [whole, whole + Data([1, 2, 3])] {
      try good.write(to: url)
      XCTAssertNoThrow(try DJIVideoFile.validate(url))
    }
    for bad in [whole.dropLast(), whole.prefix(20), whole.dropFirst(16), Data()] {
      try Data(bad).write(to: url)
      XCTAssertThrowsError(try DJIVideoFile.validate(url))
    }
  }

  func testAVideosPictureIsReadFromWhereTheListPlacesIt() async throws {
    let place = add()
    let video = DJIVideo(handle: 0x4001_0001, path: path, bytes: bytes, seconds: 5, picture: place)
    let thumbnails = DJIThumbnails(http: drone)
    let picture = try await thumbnails.thumbnail(for: .init(kind: .video(video), captured: nil))
    XCTAssertEqual(picture, DJIPretendDrone.preview(4))
    XCTAssertTrue(drone.downloadedPaths.isEmpty)
  }

  func testAVideoTooLongForTheListIsMeasuredOnTheDrone() async throws {
    let long: Int64 = 5_000_000_000
    drone.add(path, .init(head: Data(), bytes: long, date: .now))
    // A picture near the start fits in the listed size too.
    for picture in [4_999_000_000..<4_999_100_000, 4_000..<9_000] as [Range<Int64>] {
      let video = DJIVideo(
        handle: 0x4001_0001, path: path, bytes: Int64(UInt32(truncatingIfNeeded: long)),
        seconds: 600, picture: picture)
      let events = DJILibrary(http: drone).discover(
        storage: 1, photos: { DJIPhotoListing(photos: [], videos: [video]) })
      var listed: [DJIImportItem] = []
      for try await event in events {
        guard case .photos(let items, _) = event else { continue }
        listed = items
        break
      }
      XCTAssertEqual(listed.map(\.bytes), [long])
      XCTAssertEqual(listed.first?.seconds, 600)
    }
  }
}
