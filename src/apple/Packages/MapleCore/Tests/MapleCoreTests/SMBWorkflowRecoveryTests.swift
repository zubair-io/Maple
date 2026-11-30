import Foundation
import XCTest

@testable import MapleCore
@testable import MapleEditModel
@testable import MapleFormats
@testable import MapleSourceSMB

final class SMBWorkflowRecoveryTests: XCTestCase {
  func testSourceBatchSavePreservesAdoptedHistoryAndSnapshots() async throws {
    let fixture = try await OwnedSMBWorkflowFixture.open(testCase: self)
    do {
      let ref = try await fixture.image()
      let store = SMBSidecarStore(source: fixture.source, ref: ref)
      let loaded = try await store.load()
      try await store.commitSemantic(
        model: loaded.0, culling: loaded.1, action: "adjustment", label: "Before batch")
      let document = try await store.readWorkflowXML()
      let current = try XCTUnwrap(document)
      let checkpoint = try WorkflowSidecarCore.checkpoint(xmp: current)
      let snapshot = WorkflowSnapshot(
        id: UUID().uuidString.lowercased(), name: "Keep snapshot", createdAtMs: 1,
        adjustmentXmp: checkpoint)
      let seeded = try WorkflowSidecarCore.snapshot(snapshot, in: current)
      let sidecar = fixture.share.appendingPathComponent("photo.xmp")
      try seeded.write(to: sidecar, atomically: true, encoding: .utf8)
      let adopted = try XCTUnwrap(WorkflowSidecarCore.read(xmp: seeded))
      var model = loaded.0
      model.exposure = 1.25
      try await fixture.source.writeXMP(Sidecar(model: model, culling: loaded.1), for: ref)
      let saved = try String(contentsOf: sidecar, encoding: .utf8)
      XCTAssertEqual(try XMPParser.parse(saved).0.exposure, 1.25)
      XCTAssertEqual(try WorkflowSidecarCore.read(xmp: saved), adopted)
      XCTAssertTrue(saved.contains("<foreign:Audit"))
      XCTAssertEqual(try Data(contentsOf: fixture.raw), fixture.original)
    } catch {
      await fixture.close()
      throw error
    }
    await fixture.close()
  }

  func testSourceWriteRetainsItsPublicationAfterALostRenameReply() async throws {
    let fixture = try await OwnedSMBWorkflowFixture.open(testCase: self)
    let proxy = try await OwnedSMBPublicationProxy.open(fixture)
    do {
      await fixture.source.disconnect()
      try await fixture.source.connect(credentials: proxy.credentials)
      let ref = try await fixture.image()
      var model = AdjustmentModel.default
      model.exposure = 1.75
      try proxy.arm()
      try await fixture.source.writeXMP(Sidecar(model: model, culling: CullingState()), for: ref)
      XCTAssertTrue(proxy.droppedAcknowledgement)
      let xml = try XCTUnwrap(
        String(
          data: Data(contentsOf: fixture.share.appendingPathComponent("photo.xmp")), encoding: .utf8
        ))
      XCTAssertEqual(try XMPParser.parse(xml).0.exposure, 1.75)
      XCTAssertEqual(XMPParser.parseMetadata(xml).caption, "Caption A")
      XCTAssertTrue(xml.contains("<foreign:Audit"))
      XCTAssertEqual(try Data(contentsOf: fixture.raw), fixture.original)
    } catch {
      await proxy.close()
      await fixture.close()
      throw error
    }
    await proxy.close()
    await fixture.close()
  }

  func testAcceptedSemanticEditSurvivesLostNetworkAcknowledgementWithoutDuplicateHistory()
    async throws
  {
    try await exerciseLostAcknowledgement(concurrentSave: false)
  }

  func testAcceptedRetryPreservesAnotherClientsLaterSave() async throws {
    try await exerciseLostAcknowledgement(concurrentSave: true)
  }

  func testStaleFirstEditMergesAnotherClientsConfirmedSave() async throws {
    try await exerciseStaleSave(semantic: true)
  }

  func testStaleOrdinarySaveMergesAnotherClientsConfirmedSave() async throws {
    try await exerciseStaleSave(semantic: false)
  }

  private func exerciseStaleSave(semantic: Bool) async throws {
    let fixture = try await OwnedSMBWorkflowFixture.open(testCase: self)
    let ref = try await fixture.image()
    let stale = SMBSidecarStore(source: fixture.source, ref: ref)
    let loaded = try await stale.load()
    var staleModel = loaded.0
    staleModel.exposure = 1.5
    let observer = SMBSource()
    try await observer.connect(credentials: fixture.credentials)
    let refs = try await observer.images()
    let observedRef = try XCTUnwrap(refs.first)
    let later = SMBSidecarStore(source: observer, ref: observedRef)
    let fresh = try await later.load()
    var freshModel = fresh.0
    freshModel.contrast = 25
    try await later.commitSemantic(
      model: freshModel, culling: fresh.1, action: "adjustment", label: "Another client's save")
    let otherXML = try await later.readWorkflowXML()
    let otherRecord = try WorkflowSidecarCore.read(xmp: XCTUnwrap(otherXML))
    let otherEntry = try XCTUnwrap(otherRecord?.history.last)
    if semantic {
      try await stale.commitSemantic(
        model: staleModel, culling: loaded.1, action: "adjustment", label: "Stale edit")
    } else {
      try await stale.writeConfirmed(model: staleModel, culling: loaded.1)
    }
    let actualXML = try await later.readWorkflowXML()
    let actual = try XCTUnwrap(actualXML)
    let merged = try XMPParser.parse(actual).0
    XCTAssertEqual(merged.exposure, 1.5, accuracy: 1e-9)
    XCTAssertEqual(merged.contrast, 25, accuracy: 1e-9, "the other client's save is kept")
    let history = try XCTUnwrap(WorkflowSidecarCore.read(xmp: actual)).history
    XCTAssertEqual(history.first, otherEntry)
    XCTAssertEqual(
      history.map(\.label), ["Another client's save"] + (semantic ? ["Stale edit"] : []))
    XCTAssertFalse(history.contains { $0.action == "external" }, "a recorded save is not external")
    XCTAssertEqual(XMPParser.parseMetadata(actual).caption, "Caption A")
    XCTAssertTrue(actual.contains("<foreign:Audit"))
    await observer.disconnect()
    await fixture.close()
  }

  func testQueuedEditsAdvanceOnlyThroughTheirOwnConfirmedDocuments() async throws {
    let fixture = try await OwnedSMBWorkflowFixture.open(testCase: self)
    let ref = try await fixture.image()
    let store = SMBSidecarStore(source: fixture.source, ref: ref)
    let loaded = try await store.load()
    var first = loaded.0
    first.exposure = 1
    var second = loaded.0
    second.exposure = 2
    let firstEdit = Task {
      try await store.commitSemantic(
        model: first, culling: loaded.1, action: "adjustment", label: "First")
    }
    // Independently scheduled callers have no promised admission order.
    // Each accepted history entry must retain its own model in either order.
    let secondEdit = Task {
      try await store.commitSemantic(
        model: second, culling: loaded.1, action: "adjustment", label: "Second")
    }
    try await firstEdit.value
    try await secondEdit.value
    let xml = try await store.readWorkflowXML()
    let confirmed = try XCTUnwrap(xml)
    let record = try XCTUnwrap(WorkflowSidecarCore.read(xmp: confirmed))
    XCTAssertEqual(record.history.count, 2)
    XCTAssertEqual(Set(record.history.map(\.label)), Set(["First", "Second"]))
    let expected: [String: Double] = ["First": 1, "Second": 2]
    for entry in record.history {
      XCTAssertEqual(
        try XMPParser.parse(entry.adjustmentXmp).0.exposure, try XCTUnwrap(expected[entry.label]))
    }
    let finalEntry = try XCTUnwrap(record.history.last)
    XCTAssertEqual(
      try XMPParser.parse(confirmed).0.exposure,
      try XMPParser.parse(finalEntry.adjustmentXmp).0.exposure)
    let original = try await fixture.source.rawBytes(for: ref)
    XCTAssertEqual(original, fixture.original)
    await fixture.close()
  }

  func testOrdinarySaveRetriesTheIdenticalAcceptedDocument() async throws {
    let fixture = try await OwnedSMBWorkflowFixture.open(testCase: self)
    let proxy = try await OwnedSMBPublicationProxy.open(fixture)
    await fixture.source.disconnect()
    try await fixture.source.connect(credentials: proxy.credentials)
    let ref = try await fixture.image()
    let store = SMBSidecarStore(source: fixture.source, ref: ref)
    let loaded = try await store.load()
    var model = loaded.0
    model.exposure = 1.75
    try proxy.arm()
    do {
      try await store.writeConfirmed(model: model, culling: loaded.1)
      XCTFail("The accepted rename's network acknowledgement must be lost")
    } catch {
      XCTAssertTrue(proxy.droppedAcknowledgement)
    }
    let observer = SMBSource()
    try await observer.connect(credentials: fixture.credentials)
    let observed = try await observer.images()
    let observedRef = try XCTUnwrap(observed.first)
    let accepted = try await observer.readWorkflowSidecar(
      for: observedRef, variantId: WorkflowContract.primaryVariantID)
    await fixture.source.disconnect()
    try await fixture.source.connect(credentials: fixture.credentials)
    _ = try await fixture.image()
    await store.flush()
    let retried = try await store.readWorkflowXML()
    XCTAssertEqual(retried, accepted)
    XCTAssertEqual(try XMPParser.parse(XCTUnwrap(retried)).0.exposure, 1.75)
    await observer.disconnect()
    await proxy.close()
    await fixture.close()
  }

  private func exerciseLostAcknowledgement(concurrentSave: Bool) async throws {
    let fixture = try await OwnedSMBWorkflowFixture.open(testCase: self)
    let proxy = try await OwnedSMBPublicationProxy.open(fixture)
    await fixture.source.disconnect()
    try await fixture.source.connect(credentials: proxy.credentials)
    let ref = try await fixture.image()
    let store = SMBSidecarStore(source: fixture.source, ref: ref)
    var model = try await store.load().0
    model.exposure = 1.5
    try proxy.arm()
    do {
      try await store.commitSemantic(
        model: model, culling: CullingState(), action: "adjustment", label: "Captured exposure")
      XCTFail("The accepted rename's network acknowledgement must be lost")
    } catch {
      XCTAssertTrue(proxy.droppedAcknowledgement)
    }
    let observer = SMBSource()
    try await observer.connect(credentials: fixture.credentials)
    let observed = try await observer.images()
    let observedRef = try XCTUnwrap(observed.first)
    let acceptedXML = try await observer.readWorkflowSidecar(
      for: observedRef, variantId: WorkflowContract.primaryVariantID)
    let accepted = try XCTUnwrap(acceptedXML)
    let record = try XCTUnwrap(WorkflowSidecarCore.read(xmp: accepted))
    XCTAssertEqual(record.history.count, 1)
    XCTAssertEqual(try XMPParser.parse(accepted).0.exposure, 1.5)
    let expected = try await advanceIfNeeded(
      concurrentSave, accepted: accepted, source: observer, ref: observedRef)
    await fixture.source.disconnect()
    try await fixture.source.connect(credentials: fixture.credentials)
    _ = try await fixture.image()
    await store.flush()
    let retriedXML = try await store.readWorkflowXML()
    let retried = try XCTUnwrap(retriedXML)
    let retriedRecord = try XCTUnwrap(WorkflowSidecarCore.read(xmp: retried))
    XCTAssertEqual(retriedRecord.history.count, concurrentSave ? 2 : 1)
    XCTAssertEqual(retried, expected)
    XCTAssertEqual(XMPParser.parseMetadata(retried).caption, "Caption A")
    XCTAssertTrue(retried.contains("<foreign:Audit"))
    if concurrentSave {
      var next = model
      next.contrast = 40
      try await store.commitSemantic(
        model: next, culling: CullingState(), action: "adjustment", label: "Still stale")
      let mergedXML = try await observer.readWorkflowSidecar(
        for: observedRef, variantId: WorkflowContract.primaryVariantID)
      let merged = try XCTUnwrap(mergedXML)
      XCTAssertEqual(try XMPParser.parse(merged).0.exposure, 2.25, accuracy: 1e-9)
      XCTAssertEqual(try XMPParser.parse(merged).0.contrast, 40, accuracy: 1e-9)
      let mergedHistory = try XCTUnwrap(WorkflowSidecarCore.read(xmp: merged)).history
      XCTAssertEqual(
        mergedHistory.map(\.label),
        ["Captured exposure", "Another client's later save", "Still stale"])
      XCTAssertEqual(Set(mergedHistory.map(\.id)).count, 3)
    }
    let remoteOriginal = try await observer.rawBytes(for: observedRef)
    XCTAssertEqual(remoteOriginal, fixture.original)
    await observer.disconnect()
    await proxy.close()
    await fixture.close()
  }
  private func advanceIfNeeded(
    _ enabled: Bool, accepted: String, source: SMBSource, ref: ImageRef
  ) async throws -> String {
    guard enabled else { return accepted }
    let later = SMBSidecarStore(source: source, ref: ref)
    let loaded = try await later.load()
    var model = loaded.0
    model.exposure = 2.25
    try await later.commitSemantic(
      model: model, culling: loaded.1, action: "adjustment", label: "Another client's later save")
    let xml = try await later.readWorkflowXML()
    return try XCTUnwrap(xml)
  }

}
