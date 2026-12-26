import XCTest

@testable import MapleDJI

final class DJIWLMTests: XCTestCase {
  func testIdentityPortReportMatchesAnonymizedWorkingFlyRequest() throws {
    let report = try DJIWLM.identityReport(identity: "12345678-1234-1234-", remotePort: 9003)
    XCTAssertEqual(report.count, 24)
    XCTAssertEqual(Array(report.prefix(4)), [1, 0x2b, 0x23, 0])
    XCTAssertEqual(Array(report.dropFirst(4)), Array("12345678-1234-1234-".utf8) + [0])
    XCTAssertThrowsError(try DJIWLM.identityReport(identity: "12345678-1234-1234-", remotePort: 0))
    XCTAssertThrowsError(try DJIWLM.identityReport(identity: "short", remotePort: 9003))
  }

  func testBeaconUsesNativeFieldOffsetsAndFreshSessionValues() throws {
    let identity = "12345678-1234-1234-"
    let first = try DJIWLM.identityBeacon(
      identity: identity, counter: 0x1234_5678, uptimeMilliseconds: 0x3456_789a, session: 0xabcd)
    XCTAssertEqual(first.count, 55)
    XCTAssertEqual(first[0], 5)
    XCTAssertEqual(Array(first[1..<24]), [4, 2, 0] + Array(identity.utf8) + [0])
    XCTAssertEqual(Array(first[24..<27]), [5, 1, 4])
    XCTAssertEqual(first.u32(39), 0x1234_5678)
    XCTAssertEqual(first.u32(43), 0x3456_789a)
    XCTAssertEqual(first.u16(49), 0xabcd)
    XCTAssertEqual(Array(first[51..<55]), [0, 0, 1, 0])
    let next = try DJIWLM.identityBeacon(
      identity: identity, counter: 2, uptimeMilliseconds: 1000, session: 0xbcde)
    XCTAssertEqual(Array(first[..<39]), Array(next[..<39]))
    XCTAssertNotEqual(Array(first[49..<51]), Array(next[49..<51]))
  }

  func testBeaconRejectsInvalidLocalIdentitiesAndZeroSession() {
    for identity in [
      "", "short", String(repeating: "é", count: 19), String(repeating: "\0", count: 19),
    ] {
      XCTAssertThrowsError(
        try DJIWLM.identityBeacon(identity: identity, counter: 1, uptimeMilliseconds: 0, session: 1)
      )
    }
    XCTAssertThrowsError(
      try DJIWLM.identityBeacon(
        identity: "12345678-1234-1234-", counter: 1, uptimeMilliseconds: 0, session: 0))
  }

  func testModernHintAcknowledgmentPreservesUnknownFieldsAndRouting() throws {
    let localID = try DJIWLM.deviceID(identity: "12345678-1234-1234-")
    let peerID: [UInt8] = [0, 0, 14] + Array("ABCDEFGHIJKLMNOPQRS".utf8) + [0]
    var body = (0..<61).map(UInt8.init)
    body.replaceSubrange(1..<24, with: peerID)
    body.replaceSubrange(24..<47, with: localID)
    let request = DJIFrame(
      sender: 0xe9, receiver: 0xee, sequence: 0x8123, flags: 0x40, set: 0x51,
      command: 0x17, payload: body)
    let reply = try XCTUnwrap(
      DJIWLM.registrationReply(to: request, localID: localID, peerID: peerID))
    XCTAssertEqual(reply.sender, request.receiver)
    XCTAssertEqual(reply.receiver, request.sender)
    XCTAssertEqual(reply.sequence, request.sequence)
    XCTAssertEqual(reply.flags, 0xc0)
    XCTAssertEqual(reply.command, 0x17)
    var expected = body
    expected[53] = 0
    XCTAssertEqual(reply.payload, expected)
    XCTAssertEqual(DJIFrame.scan(reply.bytes), [reply])
    XCTAssertNil(DJIWLM.registrationReply(to: reply, localID: localID, peerID: peerID))
    XCTAssertNil(DJIWLM.registrationReply(to: request, localID: peerID, peerID: localID))
    let unrelated = DJIFrame(set: 0x51, command: 0x17, payload: Array(body.dropLast()))
    XCTAssertNil(DJIWLM.registrationReply(to: unrelated, localID: localID, peerID: peerID))
  }

  func testPeerIdentityRequiresCompleteBeaconAndNonzeroSession() throws {
    let payload = try DJIWLM.identityBeacon(
      identity: "12345678-1234-1234-", counter: 1, uptimeMilliseconds: 100, session: 0xabcd)
    let beacon = DJIFrame(set: 0x51, command: 0x13, payload: payload)
    XCTAssertEqual(DJIWLM.peerDeviceID(from: beacon), Array(payload[1..<24]))
    var zeroSession = payload
    zeroSession[49] = 0
    zeroSession[50] = 0
    XCTAssertNil(
      DJIWLM.peerDeviceID(from: DJIFrame(set: 0x51, command: 0x13, payload: zeroSession)))
    XCTAssertNil(
      DJIWLM.peerDeviceID(
        from: DJIFrame(set: 0x51, command: 0x13, payload: Array(payload.dropLast()))))
  }

  func testModernEnvelopeUsesOwnHashAndFullCounter() throws {
    let identity = "12345678-1234-1234-"
    XCTAssertEqual(try DJIWLM.localIDHash(identity: identity), 0xec05_96c8)
    let inner = DJIFrame(receiver: 1, sequence: 77, set: 0, command: 0x26, payload: [0x4a])
    let outer = try DJIWLM.envelope(inner, identity: identity, sequence: 0x1234_5678)
    XCTAssertEqual(outer.sender, 0x3b)
    XCTAssertEqual(outer.receiver, 0xe9)
    XCTAssertEqual(outer.sequence, 0x5678)
    let tail = Array(outer.payload.suffix(22))
    XCTAssertEqual(tail.u32(0), 0xec05_96c8)
    XCTAssertEqual(tail[4], 2)
    XCTAssertEqual(tail.u32(5), 0x1234_5678)
    XCTAssertEqual(Array(tail[9..<15]), [255, 255, 255, 255, 1, 0x82])
    XCTAssertEqual(DJIFrame.scan(outer.bytes), [outer, inner])
    XCTAssertThrowsError(
      try DJIWLM.envelope(
        DJIFrame(command: 1, payload: [UInt8](repeating: 0, count: 973)), identity: identity,
        sequence: 1))
  }

  func testCapabilityAckRequiresKnownPeerHashAndObservedTLVs() throws {
    let local = try DJIWLM.deviceID(identity: "12345678-1234-1234-")
    let peer = try DJIWLM.deviceID(identity: "abcdefab-abcd-abcd-")
    let peerHash = try DJIWLM.localIDHash(identity: "abcdefab-abcd-abcd-")
    let body =
      [UInt8]([0, 2, 0]) + .le32(peerHash) + [49, 0]
      + [11, 9] + [UInt8](repeating: 0, count: 9)
      + [6, 17] + [UInt8](repeating: 0, count: 17)
      + [10, 17] + [UInt8](repeating: 0, count: 17)
    let request = DJIFrame(
      sender: 0xe9, receiver: 0xee, sequence: 12, set: 0x51, command: 0x41, payload: body)
    let reply = try XCTUnwrap(DJIWLM.capabilityReply(to: request, localID: local, peerID: peer))
    XCTAssertEqual(
      reply.payload, [0, 0, 0, 2, 0] + [UInt8].le32(0xec05_96c8) + [6, 0, 11, 0, 6, 0, 10, 0])
    XCTAssertEqual(reply.sequence, request.sequence)
    XCTAssertEqual(reply.flags, 0xc0)
    XCTAssertNil(DJIWLM.capabilityReply(to: request, localID: local, peerID: local))
    XCTAssertNil(DJIWLM.capabilityReply(to: reply, localID: local, peerID: peer))
  }
}
