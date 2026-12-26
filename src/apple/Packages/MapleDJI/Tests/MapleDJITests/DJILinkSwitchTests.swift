import XCTest

@testable import MapleDJI

final class DJILinkSwitchTests: XCTestCase {
  private let local: [UInt8] = [4, 2, 0] + Array("12345678-1234-1234-".utf8) + [0]
  private let peer: [UInt8] = [0, 0, 14] + Array("ABCDEFGHIJKLMNOPQRS".utf8) + [0]

  private func modes(_ links: [UInt8], _ services: [UInt8], version: UInt8 = 5) throws
    -> DJILinkModes
  {
    var payload = [UInt8](repeating: 0, count: 55)
    payload[0] = version
    payload.replaceSubrange(1..<24, with: peer)
    payload.replaceSubrange(24..<27, with: links)
    payload[49] = 1
    payload.replaceSubrange(52..<54, with: services)
    return try XCTUnwrap(
      DJILinkModes(beacon: DJIFrame(set: 0x51, command: 0x13, payload: payload)))
  }

  private func change() throws -> DJILinkSwitch {
    DJILinkSwitch(
      localID: local, peerID: peer, modes: try modes([1, 1, 1], [0, 0]), sequence: 9)
  }

  private func fromDrone(
    _ command: UInt8, _ payload: [UInt8], flags: UInt8 = 0x40
  ) -> DJIFrame {
    DJIFrame(
      sender: 0xe9, receiver: 0xee, sequence: 0x1234, flags: flags, set: 0x51, command: command,
      payload: payload)
  }
  private var agreement: DJIFrame { fromDrone(8, peer + local + [5, 1, 4]) }
  private var droneResult: DJIFrame { fromDrone(6, peer + local + [0, 0, 0, 0, 0]) }
  private var heard: DJIFrame { fromDrone(6, local + [0], flags: 0xc0) }

  private func sent(_ turn: DJILinkSwitch.Turn) -> DJIFrame? {
    if case .send(let frame) = turn { frame } else { nil }
  }

  func testBeaconTellsWhetherFilesUseWiFi() throws {
    XCTAssertFalse(try modes([1, 1, 1], [0, 0]).filesUseWiFi)
    XCTAssertFalse(try modes([5, 1, 4], [0, 0]).filesUseWiFi)
    XCTAssertTrue(try modes([5, 4, 4], [2, 1]).filesUseWiFi)
    XCTAssertTrue(try modes([5, 1, 4], [0, 0], version: 4).filesUseWiFi)
    XCTAssertFalse(try modes([1, 1, 1], [0, 0], version: 4).filesUseWiFi)
    XCTAssertEqual(try modes([5, 1, 4], [0, 1]).summary, "links 5-1-4, services 0-1")
    XCTAssertNil(DJILinkModes(beacon: DJIFrame(set: 0x51, command: 0x13, payload: [5])))
  }

  func testWholeExchange() throws {
    var change = try change()
    let ask = try XCTUnwrap(sent(change.turn()))
    XCTAssertEqual(
      [ask.sender, ask.receiver, ask.flags, ask.set, ask.command], [0xee, 0xe9, 0x40, 0x51, 2])
    XCTAssertEqual(ask.payload, [5, 0xff, 4, 0, 0, 0, 2, 1, 1, 0, 0])
    XCTAssertEqual(ask.sequence, 9)

    let answers = change.accept(agreement)
    XCTAssertEqual(answers.map(\.command), [8, 6])
    XCTAssertEqual(answers.map(\.flags), [0xc0, 0x40])
    XCTAssertEqual(answers.map(\.sequence), [0x1234, 10])
    XCTAssertEqual(answers.map(\.receiver), [0xe9, 0xe9])
    XCTAssertEqual(answers[0].payload, peer + [0])
    XCTAssertEqual(answers[1].payload, local + peer + [0, 0, 0, 0, 0])

    XCTAssertEqual(change.accept(heard), [])
    XCTAssertEqual(change.step, .hear)
    XCTAssertEqual(change.turn(), .wait)

    let last = change.accept(droneResult)
    XCTAssertEqual(last.map(\.payload), [peer + [0]])
    XCTAssertEqual(last.map(\.flags), [0xc0])
    XCTAssertEqual(change.step, .done)
    XCTAssertEqual(change.turn(), .over)
  }

  func testOurResultIsSentUntilTheDroneHeardIt() throws {
    var change = try change()
    _ = change.accept(agreement)
    _ = change.accept(droneResult)
    XCTAssertEqual(change.step, .tell)
    XCTAssertEqual(sent(change.turn())?.command, 6)
    _ = change.accept(heard)
    XCTAssertEqual(change.step, .done)
  }

  func testALostAgreementStillEndsWithOurResult() throws {
    var change = try change()
    _ = change.accept(droneResult)
    XCTAssertEqual(sent(change.turn())?.command, 6)
  }

  func testAnAgreementAfterTheLastTryIsStillFollowedThrough() throws {
    var change = try change()
    for _ in 0..<DJILinkSwitch.tries { XCTAssertEqual(sent(change.turn())?.command, 2) }
    XCTAssertEqual(change.turn(), .over)
    XCTAssertEqual(change.accept(agreement).map(\.command), [8, 6])
    for _ in 0..<DJILinkSwitch.tries { XCTAssertEqual(sent(change.turn())?.command, 6) }
    XCTAssertEqual(change.turn(), .over)
  }

  func testAFailureIsKeptWithItsCode() throws {
    var change = try change()
    XCTAssertEqual(
      change.accept(fromDrone(6, peer + local + [5, 0, 0, 0, 0])).map(\.payload), [peer + [5]])
    XCTAssertEqual(change.step, .failed(code: 5))
    XCTAssertEqual(change.turn(), .over)
  }

  func testMessagesFromOthersAndShortOnesAreIgnored() throws {
    var change = try change()
    for frame in [
      fromDrone(8, local + local + [5, 1, 4]), fromDrone(8, peer + local + [5]),
      fromDrone(6, peer + local), fromDrone(0x17, peer + local + [5, 1, 4]),
      fromDrone(6, peer + [0], flags: 0xc0), fromDrone(6, [], flags: 0xc0),
    ] { XCTAssertEqual(change.accept(frame), []) }
    XCTAssertEqual(change.step, .ask)
  }
}
