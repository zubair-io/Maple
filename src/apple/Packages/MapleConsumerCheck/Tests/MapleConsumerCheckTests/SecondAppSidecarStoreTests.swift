// SecondAppSidecarStoreTests.swift — the second app's own sidecar store,
// against real sidecar files: every assertion reads the file back.

import MapleLibrary
import XCTest

@testable import MapleConsumerCheck

final class SecondAppSidecarStoreTests: XCTestCase {
  private var folder: URL!
  private var sidecarURL: URL { folder.appendingPathComponent("IMG_1.xmp") }

  override func setUpWithError() throws {
    folder = FileManager.default.temporaryDirectory
      .appendingPathComponent("maple-consumer-check-\(UUID().uuidString)", isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
  }

  override func tearDownWithError() throws {
    try FileManager.default.removeItem(at: folder)
  }

  private func onDisk() throws -> String { try String(contentsOf: sidecarURL, encoding: .utf8) }

  private func write(_ xml: String) throws {
    try Data(xml.utf8).write(to: sidecarURL, options: .atomic)
  }

  private func exposed(_ stops: Double) -> AdjustmentModel {
    var model = AdjustmentModel.default
    model.exposure = stops
    return model
  }

  func testAStaleSaveIsMergedOntoTheFileAndPublishedForTheEditor() async throws {
    try write(XMPSerializer.serialize(model: .default, culling: CullingState()))
    let store = SecondAppSidecarStore(sidecarURL: sidecarURL)
    _ = try await store.load()
    let merges = MergeLog(await store.reconciliations())

    try write(XMPSerializer.serialize(model: .default, culling: CullingState(stars: 4)))
    try await store.writeConfirmed(model: exposed(0.5), culling: CullingState())

    let next = await merges.next()
    let merged = try XCTUnwrap(next)
    XCTAssertEqual(merged.xml, try onDisk(), "what the editor is handed is what the file now holds")
    XCTAssertEqual(merged.model, exposed(0.5))
    let (model, culling) = try XMPParser.parse(try onDisk())
    XCTAssertEqual(model.exposure, 0.5, accuracy: 0.0001, "this device's edit is kept")
    XCTAssertEqual(culling.stars, 4, "and so is the other device's rating")

    await store.confirmAdoption(of: merged.xml)
    try await store.writeConfirmed(model: exposed(0.5), culling: CullingState(stars: 4))
    let (_, saved) = try await SecondAppSidecarStore(sidecarURL: sidecarURL).load()
    XCTAssertEqual(saved.stars, 4)
  }

  func testAFileAnotherDeviceMadeAfterAnAbsentReadIsMergedNotOverwritten() async throws {
    let store = SecondAppSidecarStore(sidecarURL: sidecarURL)
    let read = try await store.loadIfPresent()
    XCTAssertNil(read, "the photo had no sidecar when the editor opened it")
    let merges = MergeLog(await store.reconciliations())

    try write(XMPSerializer.serialize(model: .default, culling: CullingState(stars: 4)))
    try await store.writeConfirmed(model: exposed(0.5), culling: CullingState())

    let (model, culling) = try XMPParser.parse(try onDisk())
    XCTAssertEqual(model.exposure, 0.5, accuracy: 0.0001, "this device's edit is kept")
    XCTAssertEqual(culling.stars, 4, "and the other device's file was not overwritten")
    let next = await merges.next()
    XCTAssertEqual(next?.xml, try onDisk())
  }

  func testASaveBeforeTheEditorAdoptsAMergeIsComparedWithWhatItLastSaved() async throws {
    try write(XMPSerializer.serialize(model: .default, culling: CullingState()))
    let store = SecondAppSidecarStore(sidecarURL: sidecarURL)
    _ = try await store.load()
    let merges = MergeLog(await store.reconciliations())
    try write(XMPSerializer.serialize(model: .default, culling: CullingState(stars: 4)))
    try await store.writeConfirmed(model: exposed(0.5), culling: CullingState())
    let first = await merges.next()
    XCTAssertEqual(first?.xml, try onDisk())

    try await store.writeConfirmed(model: exposed(0), culling: CullingState())

    let (model, culling) = try XMPParser.parse(try onDisk())
    XCTAssertEqual(model.exposure, 0, accuracy: 0.0001, "the editor's reversal lands")
    XCTAssertEqual(culling.stars, 4, "and the rating it never adopted is not undone")
    let second = await merges.next()
    XCTAssertEqual(second?.xml, try onDisk(), "the editor is handed the newer merge")

    await store.confirmAdoption(of: try XCTUnwrap(first).xml)
    try await store.writeConfirmed(model: exposed(0), culling: CullingState())
    let (_, kept) = try XMPParser.parse(try onDisk())
    XCTAssertEqual(kept.stars, 4, "confirming a merge that is no longer the newest changes nothing")
  }

  func testARealEditLeavesAHistoryEntryThatTheNextOneFollows() async throws {
    let store = SecondAppSidecarStore(sidecarURL: sidecarURL)
    _ = try await store.loadIfPresent()

    try await store.commitSemantic(
      model: exposed(0.5), culling: CullingState(), action: "adjustment", label: "Exposure")
    let first = try XCTUnwrap(try WorkflowSidecarCore.read(xmp: try onDisk()))
    XCTAssertEqual(first.history.map(\.action), ["adjustment"])
    XCTAssertEqual(first.history.map(\.label), ["Exposure"])
    XCTAssertEqual(first.history.first?.writer, WorkflowContract.appleWriter)
    XCTAssertEqual(first.history.first?.parentId, "")

    try await store.commitSemantic(
      model: exposed(1), culling: CullingState(), action: "adjustment", label: "Exposure again")
    let second = try XCTUnwrap(try WorkflowSidecarCore.read(xmp: try onDisk()))
    XCTAssertEqual(second.history.map(\.label), ["Exposure", "Exposure again"])
    XCTAssertEqual(second.history.last?.parentId, first.history.first?.id)
    XCTAssertEqual(
      try WorkflowSidecarCore.headId(
        xmp: try onDisk(), variantId: WorkflowContract.primaryVariantID),
      second.history.last?.id)
    let (model, _) = try XMPParser.parse(try onDisk())
    XCTAssertEqual(model.exposure, 1, accuracy: 0.0001)
  }

  func testASnapshotAndAnotherAppsFieldsSurviveALaterSave() async throws {
    let foreign = "xmp.did:kept-by-the-second-app"
    try write(
      XMPSerializer.serialize(model: .default, culling: CullingState())
        .replacingOccurrences(
          of: "<rdf:Description ",
          with:
            "<rdf:Description xmlns:xmpMM=\"http://ns.adobe.com/xap/1.0/mm/\" xmpMM:DocumentID=\"\(foreign)\" "
        ))
    XCTAssertTrue(try onDisk().contains(foreign), "the fixture carries a field Maple does not model")
    let store = SecondAppSidecarStore(sidecarURL: sidecarURL)
    _ = try await store.load()
    let initial = try onDisk()
    let snapshot = WorkflowSnapshot(
      id: UUID().uuidString.lowercased(), name: "Before the trip", createdAtMs: 1,
      adjustmentXmp: try WorkflowSidecarCore.checkpoint(xmp: initial))
    _ = try await store.publishWorkflow(
      .snapshot(expectedXmp: initial, initialXmp: nil, snapshot: snapshot))
    XCTAssertEqual(try WorkflowSidecarCore.read(xmp: try onDisk())?.snapshots, [snapshot])

    try await store.writeConfirmed(model: exposed(0.5), culling: CullingState(stars: 2))
    try await store.commitSemantic(
      model: exposed(0.75), culling: CullingState(stars: 2), action: "adjustment",
      label: "Exposure")

    let reloaded = try onDisk()
    let workflow = try XCTUnwrap(try WorkflowSidecarCore.read(xmp: reloaded))
    XCTAssertEqual(workflow.snapshots, [snapshot], "the snapshot outlives both saves")
    XCTAssertEqual(workflow.history.map(\.label), ["Exposure"])
    XCTAssertTrue(reloaded.contains(foreign), "and so does the field Maple does not model")
    let (model, culling) = try XMPParser.parse(reloaded)
    XCTAssertEqual(model.exposure, 0.75, accuracy: 0.0001)
    XCTAssertEqual(culling.stars, 2)
  }

  func testAWorkflowActionAgainstAChangedFileIsRefusedAndTheFileIsLeftAlone() async throws {
    let current = XMPSerializer.serialize(model: .default, culling: CullingState())
    try write(current)
    let store = SecondAppSidecarStore(sidecarURL: sidecarURL)
    let entry = WorkflowHistoryEntry(
      id: UUID().uuidString, createdAtMs: 1, action: "restore", label: "Restore", parentId: "",
      writer: WorkflowContract.appleWriter, adjustmentXmp: current)
    do {
      _ = try await store.publishWorkflow(.restore(expectedXmp: "not what is there", entry: entry))
      XCTFail("an action built on another document must be refused")
    } catch let error as WorkflowSidecarError {
      XCTAssertFalse(error.localizedDescription.isEmpty)
    }
    XCTAssertEqual(try onDisk(), current)
    let variants = try await store.listWorkflowVariants()
    XCTAssertEqual(variants.map(\.variantId), [WorkflowContract.primaryVariantID])
    XCTAssertEqual(variants.first?.filename, "IMG_1.xmp")
    XCTAssertEqual(variants.first?.exists, true)
    _ = try await store.bindWorkflowVariant(WorkflowContract.primaryVariantID)
  }
}

/// The merges a store publishes, in order. `next()` answers `nil` when none
/// comes, so a store that fails to publish one fails the test instead of
/// hanging it.
private actor MergeLog {
  private var received: [ReconciledSidecar] = []
  private var taken = 0
  private var collecting: Task<Void, Never>?

  init(_ merges: AsyncStream<ReconciledSidecar>) {
    Task { await self.collect(merges) }
  }

  private func collect(_ merges: AsyncStream<ReconciledSidecar>) {
    collecting = Task { for await merge in merges { self.append(merge) } }
  }

  private func append(_ merge: ReconciledSidecar) { received.append(merge) }

  func next() async -> ReconciledSidecar? {
    let deadline = ContinuousClock.now + .seconds(2)
    while received.count <= taken, ContinuousClock.now < deadline {
      try? await Task.sleep(for: .milliseconds(5))
    }
    guard received.count > taken else { return nil }
    taken += 1
    return received[taken - 1]
  }

  deinit { collecting?.cancel() }
}
