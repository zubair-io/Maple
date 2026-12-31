// PhotoKit-provenance editor persistence (#2555/#4047) into the canonical App
// Support file.
// Reuse the filesystem writer's coordination, debounce, semantic checkpoints,
// XML preservation and failed-publication retry rather than maintain two journals.
import Foundation

public actor PhotoKitSidecarStore: WorkflowSidecarStoreProtocol {
  private let phassetLocalId: String
  private let sidecars: AppSupportSidecarStore
  let writer: XMPSidecarStore

  public init(phassetLocalId: String, sidecars: AppSupportSidecarStore) {
    self.phassetLocalId = phassetLocalId
    self.sidecars = sidecars
    self.writer = XMPSidecarStore(sidecarURL: sidecars.sidecarURL(phassetLocalId: phassetLocalId))
  }

  public init(phassetLocalId: String, sidecarRoot: URL) {
    self.init(phassetLocalId: phassetLocalId, sidecars: AppSupportSidecarStore(root: sidecarRoot))
  }

  public init(phassetLocalId: String) throws {
    self.init(
      phassetLocalId: phassetLocalId,
      sidecars: AppSupportSidecarStore(root: try AppSupportSidecarStore.defaultRoot()))
  }

  public func load() async throws -> (AdjustmentModel, CullingState) {
    try await loadIfPresent() ?? (.default, CullingState())
  }

  public func loadIfPresent() async throws -> (AdjustmentModel, CullingState)? {
    // Retain AppSupportSidecarStore's explicit UTF-8 corruption error contract.
    _ = try sidecars.read(phassetLocalId: phassetLocalId)
    return try await writer.loadIfPresent()
  }

  public func discardLoaded() async { await writer.discardLoaded() }

  public func update(model: AdjustmentModel, culling: CullingState) async {
    await writer.update(model: model, culling: culling)
  }

  public func update(model: AdjustmentModel, culling: CullingState, metadata: XmpMetadata) async {
    await writer.update(model: model, culling: culling, metadata: metadata)
  }

  public func flush() async { await writer.flush() }

  public func writeConfirmed(model: AdjustmentModel, culling: CullingState) async throws {
    try await writer.writeConfirmed(model: model, culling: culling)
  }

  public func commitSemantic(
    model: AdjustmentModel, culling: CullingState, action: String, label: String
  ) async throws {
    try await writer.commitSemantic(model: model, culling: culling, action: action, label: label)
  }

  public func readWorkflowXML() async throws -> String? {
    try await writer.readWorkflowXML()
  }

  public func publishWorkflow(_ command: WorkflowPublication) async throws -> String {
    try await writer.publishWorkflow(command)
  }

  public func errors() async -> AsyncStream<Error> { await writer.errors() }
}

extension PhotoKitSidecarStore: ReconcilingSidecarStoreProtocol {
  public func reconciliations() async -> AsyncStream<ReconciledSidecar> {
    await writer.reconciliations()
  }

  public func confirmAdoption(of xml: String) async { await writer.confirmAdoption(of: xml) }
}

extension PhotoKitSidecarStore: AdoptionSettlingStore {
  package func settleForConfirmedWrite() async -> ReconciledSidecar? {
    await writer.settleForConfirmedWrite()
  }

  package func unsettledSidecarXML() async throws -> String? { try await writer.unsettledSidecarXML() }

  package func writeConfirmed(
    model: AdjustmentModel, culling: CullingState, metadata: XmpMetadata
  ) async throws {
    try await writer.writeConfirmed(model: model, culling: culling, metadata: metadata)
  }
}
