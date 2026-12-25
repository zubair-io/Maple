// AsShotUneditedTests.swift — Temp and Tint at the photo's as-shot pair read
// as unedited in the Color count and dots, and per-tool reset returns there.

import XCTest

@testable import MapleCore
@testable import MapleFormats
@testable import MapleRender

@MainActor
final class AsShotUneditedTests: EditorTestCase {

  private func freshSession(asShotCCT: Double = 5001, asShotTint: Double = 9.6) -> EditSession {
    let model = EditSession.initialModel(
      loadedModel: nil, asShotCCT: asShotCCT, asShotTint: asShotTint)
    let session = EditSession.preview(model: model)
    session.asShotCCT = asShotCCT
    session.asShotTint = asShotTint
    return session
  }

  func testFreshPhotoAtAsShotWhiteBalanceHasNoColorEdits() {
    let session = freshSession()
    XCTAssertEqual(session.editedToolCount(in: .color), 0)
    XCTAssertFalse(session.hasEdits(in: .color))
    XCTAssertFalse(session.hasEdits(.temp))
    XCTAssertFalse(session.hasEdits(.tint))
  }

  func testMovingTemperatureOffAsShotCountsAsAnEdit() {
    let session = freshSession()
    let state = EditorState(session: session)
    state.arm(tool: .temp)
    state.setArmedDisplayValue(6500)
    XCTAssertTrue(session.hasEdits(.temp))
    XCTAssertFalse(session.hasEdits(.tint))
    XCTAssertEqual(session.editedToolCount(in: .color), 1)
  }

  func testWithoutAsShotThePairFallsBackToTheCanonicalDefault() {
    let session = EditSession.preview()
    XCTAssertEqual(session.neutralDisplayValue(for: .temp), 6500, accuracy: 1e-9)
    XCTAssertEqual(session.neutralDisplayValue(for: .tint), 0, accuracy: 1e-9)
    XCTAssertEqual(session.editedToolCount(in: .color), 0)
  }

  func testOtherToolsKeepTheirCanonicalNeutral() {
    let session = freshSession()
    XCTAssertEqual(session.neutralDisplayValue(for: .colorNR), 25, accuracy: 1e-9)
    XCTAssertEqual(session.neutralDisplayValue(for: .saturation), 0, accuracy: 1e-9)
  }

  func testResetArmedTemperatureReturnsToAsShot() {
    let session = freshSession()
    let state = EditorState(session: session)
    state.arm(tool: .temp)
    state.setArmedDisplayValue(8000)
    state.resetArmedTool()
    XCTAssertEqual(session.model.temperature, 5001, accuracy: 1e-9)
    XCTAssertFalse(session.hasEdits(.temp))
    XCTAssertEqual(session.model.wbSource, .asShot)
  }

  func testSlidingBackOntoAsShotRestoresAsShotProvenance() {
    let session = freshSession()
    let fresh = session.model
    let state = EditorState(session: session)
    state.arm(tool: .temp)
    state.setArmedDisplayValue(6107)
    XCTAssertEqual(session.model.wbSource, .manual)

    state.setArmedDisplayValue(5001)

    XCTAssertEqual(session.model.wbSource, .asShot)
    XCTAssertEqual(session.model, fresh)
  }

  func testAManualPairOffAsShotStaysManual() {
    let session = freshSession()
    let state = EditorState(session: session)
    state.arm(tool: .tint)
    state.setArmedDisplayValue(20)
    state.arm(tool: .temp)
    state.setArmedDisplayValue(5001)
    XCTAssertEqual(session.model.wbSource, .manual)
  }

  func testResetColorGroupReturnsWhiteBalanceToAsShot() {
    let session = freshSession()
    let state = EditorState(session: session)
    var edited = session.model
    edited.temperature = 7200
    edited.tint = -20
    edited.saturation = 30
    session.model = edited
    XCTAssertEqual(session.editedToolCount(in: .color), 3)

    state.resetGroup(.color)

    XCTAssertEqual(session.model.temperature, 5001, accuracy: 1e-9)
    XCTAssertEqual(session.model.tint, 9.6, accuracy: 1e-9)
    XCTAssertEqual(session.model.wbSource, .asShot)
    XCTAssertEqual(session.editedToolCount(in: .color), 0)
  }

  func testResetGroupReachesSecondaryValuesOnlyWhenAsked() throws {
    let session = freshSession()
    let state = EditorState(session: session)
    let sub = try XCTUnwrap(Tool.vignette.subParams.dropFirst().first)
    let start = sub.defaultDisplayValue
    session.model[keyPath: sub.keyPath] = start + 5

    state.resetGroup(.effects)
    XCTAssertEqual(session.model[keyPath: sub.keyPath], start + 5, accuracy: 1e-9)

    state.resetGroup(.effects, includingSubParams: true)
    XCTAssertEqual(session.model[keyPath: sub.keyPath], start, accuracy: 1e-9)
  }
}
