import XCTest

@testable import MapleDJI

final class DJILinkSwitchTests: XCTestCase {
  private let local: [UInt8] = [4, 2, 0] + Array("12345678-1234-1234-".utf8) + [0]
  private let peer: [UInt8] = [0, 0, 14] + Array("ABCDEFGHIJKLMNOPQRS".utf8) + [0]

  private func beacon(links: [UInt8], services: [UInt8]) -> DJIFrame {
    var payload = [UInt8](repeating: 0, count: 55)
    payload[0] = 5
    payload.replaceSubrange(1..<24, with: peer)
    payload.replaceSubrange(24..<27, with: links)
    payload[49] = 1
    payload.replaceSubrange(52..<54, with: services)
    return DJIFrame(
      sender: 0xe9, receiver: 0xee, flags: 0, set: 0x51, command: 0x13, payload: payload)
  }

  private func request(_ command: UInt8, _ tail: [UInt8], from: [UInt8]? = nil) -> DJIFrame {
    DJIFrame(
      sender: 0xe9, receiver: 0xee, sequence: 0x1234, flags: 0x40, set: 0x51, command: command,
      payload: (from ?? peer) + local + tail)
  }

  private func modes(_ links: [UInt8], _ services: [UInt8]) throws -> DJILinkModes {
    try XCTUnwrap(DJILinkModes(beacon: beacon(links: links, services: services)))
  }

  func testBeaconTellsWhetherFilesUseWiFi() throws {
    XCTAssertFalse(try modes([1, 1, 1], [0, 0]).filesUseWiFi)
    XCTAssertFalse(try modes([5, 1, 4], [0, 0]).filesUseWiFi)
    XCTAssertTrue(try modes([5, 4, 4], [2, 1]).filesUseWiFi)
    XCTAssertEqual(try modes([5, 1, 4], [0, 1]).summary, "links 5-1-4, services 0-1")
    XCTAssertNil(DJILinkModes(beacon: DJIFrame(set: 0x51, command: 0x13, payload: [5])))
  }

  func testWholeExchange() throws {
    let radio = try modes([1, 1, 1], [0, 0])
    var change = DJILinkSwitch(localID: local, peerID: peer)
    let ask = try XCTUnwrap(change.message(modes: radio, sequence: 9))
    XCTAssertEqual(
      [ask.sender, ask.receiver, ask.flags, ask.set, ask.command], [0xee, 0xe9, 0x40, 0x51, 2])
    XCTAssertEqual(ask.payload, [5, 0xff, 4, 0, 0, 0, 2, 1, 1, 0, 0])

    let agreement = request(8, [5, 1, 4])
    let agreed = try XCTUnwrap(change.accept(agreement))
    XCTAssertEqual(
      [agreed.sender, agreed.receiver, agreed.flags, agreed.command], [0xee, 0xe9, 0xc0, 8])
    XCTAssertEqual(agreed.sequence, agreement.sequence)
    XCTAssertEqual(agreed.payload, peer + [0])
    XCTAssertEqual(change.stage, .agreed(links: [5, 1, 4]))

    let result = try XCTUnwrap(change.message(modes: radio, sequence: 10))
    XCTAssertEqual(result.command, 6)
    XCTAssertEqual(result.payload, local + peer + [0, 0, 0, 0, 0])
    XCTAssertEqual(result.payload.count, 51)

    let answer = try XCTUnwrap(change.accept(request(6, [0, 0, 0, 0, 0])))
    XCTAssertEqual(answer.payload, peer + [0])
    XCTAssertEqual(answer.flags, 0xc0)
    XCTAssertEqual(change.stage, .done)
    XCTAssertNil(change.message(modes: radio, sequence: 11))
  }

  func testARepeatedAgreementIsAnsweredAgainWithoutGoingBack() throws {
    var change = DJILinkSwitch(localID: local, peerID: peer)
    _ = change.accept(request(8, [5, 1, 4]))
    _ = change.accept(request(6, [0]))
    XCTAssertNotNil(change.accept(request(8, [5, 1, 4])))
    XCTAssertEqual(change.stage, .done)
  }

  func testAFailureIsKeptWithItsCode() throws {
    var change = DJILinkSwitch(localID: local, peerID: peer)
    XCTAssertEqual(change.accept(request(6, [5, 0, 0, 0, 0]))?.payload, peer + [5])
    XCTAssertEqual(change.stage, .failed(code: 5))
  }

  func testMessagesFromOthersAndShortOnesAreIgnored() {
    var change = DJILinkSwitch(localID: local, peerID: peer)
    XCTAssertNil(change.accept(request(8, [5, 1, 4], from: local)))
    XCTAssertNil(change.accept(request(8, [5])))
    XCTAssertNil(change.accept(request(6, [])))
    XCTAssertNil(change.accept(request(0x17, [5, 1, 4])))
    var reply = request(6, [0])
    reply = DJIFrame(
      sender: reply.sender, receiver: reply.receiver, sequence: reply.sequence, flags: 0xc0,
      set: 0x51, command: 6, payload: reply.payload)
    XCTAssertNil(change.accept(reply))
    XCTAssertEqual(change.stage, .asked)
  }
}
