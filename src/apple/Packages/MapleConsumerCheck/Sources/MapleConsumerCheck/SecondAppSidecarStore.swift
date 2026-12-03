// SecondAppSidecarStore.swift — a photo's edits kept on the second app's own
// server. It is written the way Maple's own stores are: a save made from a
// stale document is merged onto what the server holds, and the merge is
// published for the editor to adopt.

import Foundation
import MapleLibrary

public actor SecondAppSidecarStore: ReconcilingSidecarStoreProtocol,
  WorkflowVariantSidecarStoreProtocol
{
  private var onServer: String?
  /// The document the editor's model still represents.
  private var observed: String?
  private let reconciled = SidecarReconciliationHub()
  private let failures = AsyncStream<Error>.makeStream()

  public init(onServer: String? = nil) {
    self.onServer = onServer
    self.observed = onServer
  }

  public var document: String? { onServer }

  /// Another device saves the same photo.
  public func anotherDeviceSaves(model: AdjustmentModel, culling: CullingState) {
    onServer = XMPSerializer.serialize(model: model, culling: culling)
  }

  // MARK: SidecarStoreProtocol

  public func load() async throws -> (AdjustmentModel, CullingState) {
    try await loadIfPresent() ?? (.default, CullingState())
  }

  public func loadIfPresent() async throws -> (AdjustmentModel, CullingState)? {
    observed = onServer
    return try onServer.map { try XMPParser.parse($0) }
  }

  public func update(model: AdjustmentModel, culling: CullingState) async {
    do {
      try await writeConfirmed(model: model, culling: culling)
    } catch {
      failures.continuation.yield(error)
    }
  }

  public func flush() async {}

  public func writeConfirmed(model: AdjustmentModel, culling: CullingState) async throws {
    let incoming = XMPSerializer.serialize(model: model, culling: culling)
    guard let current = onServer, let base = observed, current != base,
      try !WorkflowSidecarCore.holdSameAdjustments(current, base)
    else {
      onServer = incoming
      observed = incoming
      return
    }
    let merged = try WorkflowSidecarCore.reconcile(
      base: base, current: current, incoming: incoming,
      nowMs: UInt64(Date().timeIntervalSince1970 * 1000))
    onServer = merged
    guard reconciled.hasSubscribers else {
      observed = merged
      return
    }
    reconciled.publish(ReconciledSidecar(xml: merged, model: model, culling: culling))
  }

  public func errors() async -> AsyncStream<Error> { failures.stream }

  public func commitSemantic(
    model: AdjustmentModel, culling: CullingState, action: String, label: String
  ) async throws {
    try await writeConfirmed(model: model, culling: culling)
  }

  // MARK: ReconcilingSidecarStoreProtocol

  public func reconciliations() async -> AsyncStream<ReconciledSidecar> { reconciled.subscribe() }

  public func confirmAdoption(of xml: String) async { observed = xml }

  // MARK: WorkflowSidecarStoreProtocol

  public func readWorkflowXML() async throws -> String? { onServer }

  public func publishWorkflow(_ command: WorkflowPublication) async throws -> String {
    let output = try command.output(current: onServer)
    guard try output == onServer || command.acknowledged(in: output) else {
      throw WorkflowSidecarError(message: "The server did not keep this checkpoint action.")
    }
    onServer = output
    observed = output
    return output
  }

  /// The history head a new action would follow.
  public func historyHead() throws -> String {
    try WorkflowSidecarCore.headId(xmp: onServer, variantId: WorkflowContract.primaryVariantID)
  }

  // MARK: WorkflowVariantSidecarStoreProtocol

  public func listWorkflowVariants() async throws -> [WorkflowVariantSidecar] {
    let primary = WorkflowContract.primaryVariantID
    return [
      WorkflowVariantSidecar(
        variantId: primary, filename: "photo.xmp",
        workflow: try onServer.flatMap {
          try WorkflowSidecarCore.variantWorkflow(xmp: $0, variantId: primary)
        },
        exists: onServer != nil)
    ]
  }

  public func createWorkflowVariant(_ record: SidecarWorkflow, sourceVariantId: String) async throws
  {
    throw WorkflowSidecarError(message: "This server keeps one version of each photo.")
  }

  public func bindWorkflowVariant(_ variantId: String) async throws -> WorkflowVariantBinding {
    guard variantId == WorkflowContract.primaryVariantID else {
      throw WorkflowSidecarError(message: "This server keeps one version of each photo.")
    }
    return WorkflowVariantBinding(
      writer: self, sidecarURL: URL(fileURLWithPath: "/second-app/photo.xmp"))
  }
}
