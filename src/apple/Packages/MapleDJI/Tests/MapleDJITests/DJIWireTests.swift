import XCTest

@testable import MapleDJI

final class DJIWireTests: XCTestCase {
  func testCapturedWiFiRequestsAndCorruption() {
    let ssid = [UInt8].hex("550d0433020700a04007077472")
    let password = [UInt8].hex("550d0433020700a040070eb5ef")
    XCTAssertEqual(DJIFrame(sequence: 0xa000, command: 7).bytes, ssid)
    XCTAssertEqual(DJIFrame(sequence: 0xa000, command: 0x0e).bytes, password)
    XCTAssertEqual(DJIFrame.scan(ssid).count, 1)
    var corrupted = ssid
    corrupted[10] ^= 1
    XCTAssertTrue(DJIFrame.scan(corrupted).isEmpty)
  }

  func testFragmentedLongAndNestedFrames() {
    let inner = DJIFrame(set: 0, command: 0x27, payload: [UInt8](repeating: 0xa4, count: 700))
    let outer = DJIFrame(set: 0x51, command: 1, payload: inner.bytes)
    var stream = DJIStream()
    XCTAssertTrue(stream.append([0, 1, 2] + Array(outer.bytes.prefix(200))).isEmpty)
    let frames = stream.append(Array(outer.bytes.dropFirst(200)))
    XCTAssertEqual(frames, [outer, inner])
  }

  func testCredentialsRejectEncryptedAndMalformedResponses() throws {
    XCTAssertEqual(try DJIFrame.credential([0, 3, 65, 66, 67]), "ABC")
    for payload: [UInt8] in [[], [0], [0, 8, 65], [1, 1, 65], [0, 1, 0], [0, 1, 255]] {
      XCTAssertThrowsError(try DJIFrame.credential(payload))
    }
  }

  func testPairingApprovalRequiresDocumentedSignalAndLogsOnlyStatus() throws {
    let approval = DJIFrame(sender: 7, receiver: 2, command: 0x46, payload: [1])
    try approval.validatePairingApproval()
    XCTAssertEqual(approval.pairingStatusSummary, "BLE pairing 07/46 flags=40 status=01")
    for payload: [UInt8] in [[], [0], [2], [0xff], [1, 1]] {
      XCTAssertThrowsError(try DJIFrame(command: 0x46, payload: payload).validatePairingApproval())
    }
    XCTAssertThrowsError(
      try DJIFrame(flags: 0xc0, command: 0x46, payload: [1]).validatePairingApproval())
    let pairing = DJIFrame(command: 0x45, payload: [0, 2])
    XCTAssertEqual(pairing.pairingStatusSummary, "BLE pairing 07/45 flags=40 status=00 02")
    let sensitive = Array("secret".utf8)
    XCTAssertNil(DJIFrame(command: 7, payload: sensitive).pairingStatusSummary)
    XCTAssertFalse(
      DJIFrame(command: 0x45, payload: sensitive).pairingStatusSummary!.contains("secret"))
  }

  func testExplicitDNGURLAndPathValidation() throws {
    let url = try DJIMedia.originalURL(path: "DCIM/100MEDIA/DJI_0042.DNG", storage: 1)
    XCTAssertEqual(
      url.absoluteString, "http://192.168.2.1/v2?storage=1&path=DCIM/100MEDIA/DJI_0042.DNG")
    for path in [
      "DCIM/100MEDIA/DJI_0042.JPG", "../DCIM/x.DNG", "DCIM/../x.DNG", "http://elsewhere/x.DNG",
      "DCIM/100MEDIA/x.DNG?secret=1",
    ] {
      XCTAssertThrowsError(try DJIMedia.originalURL(path: path, storage: 0))
    }
  }

  func testPermissionAcknowledgementDoesNotTreatZeroAsApproval() throws {
    let notification = DJIFrame(
      sender: 0x1b, receiver: 2, sequence: 42, command: 0x46, payload: [0])
    let reply = try notification.pairingAcknowledgement()
    XCTAssertEqual(reply.sender, 2)
    XCTAssertEqual(reply.receiver, 0x1b)
    XCTAssertEqual(reply.sequence, 42)
    XCTAssertEqual(reply.flags, 0xc0)
    XCTAssertEqual(reply.payload, [0])
    XCTAssertThrowsError(try notification.validatePairingApproval()) { error in
      XCTAssertTrue(error.localizedDescription.contains("declined permission"))
    }
    XCTAssertThrowsError(try reply.pairingAcknowledgement())
  }

  func testOriginalInspectorRejectsJPEGAndPlainTIFF() async throws {
    let url = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? FileManager.default.removeItem(at: url) }
    for bytes: [UInt8] in [
      [0xff, 0xd8, 0xff, 0xe1, 0, 0, 0, 0], [0x49, 0x49, 0x2a, 0, 8, 0, 0, 0],
    ] {
      try Data(bytes).write(to: url)
      do {
        _ = try await DJIOriginalTransfer().inspect(url)
        XCTFail("Non-DNG accepted")
      } catch { XCTAssertTrue(error is ProbeFailure) }
    }
  }
}
