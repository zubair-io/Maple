// SecondAppSidecarStore.swift — a photo's edits kept by the second app, in a
// sidecar file its server syncs. It is written the way Maple's own stores
// are: a save keeps what the file holds that the editor does not model, a
// real edit leaves a history entry, a save made from a stale document is
// merged onto what the file holds, and the merge is published for the editor
// to adopt.

import Foundation
import MapleLibrary

public actor SecondAppSidecarStore: ReconcilingSidecarStoreProtocol,
  WorkflowVariantSidecarStoreProtocol
{
  public nonisolated let sidecarURL: URL
  /// What the editor's model was last known to represent: nothing read yet,
  /// or a document, which is `nil` for a file known to be absent.
  private enum Observed {
    case nothing
    case document(String?)
  }

  /// A merge the editor has been handed and has not confirmed.
  private struct Staged {
    let published: String
  }

  private var observed = Observed.nothing
  private var staged: Staged?
  private let reconciled = SidecarReconciliationHub()
  private let failures = AsyncStream<Error>.makeStream()

  public init(sidecarURL: URL) {
    self.sidecarURL = sidecarURL
  }

  private struct Action {
    let name: String
    let label: String
  }

  private func stored() throws -> String? {
    guard FileManager.default.fileExists(atPath: sidecarURL.path) else { return nil }
    return try String(contentsOf: sidecarURL, encoding: .utf8)
  }

  private func store(_ xml: String) throws {
    try Data(xml.utf8).write(to: sidecarURL, options: .atomic)
  }

  /// The editor's model as a document that keeps everything `existing`
  /// holds which the model does not: its metadata, the fields Maple does not
  /// model, and its snapshots and history.
  private func document(
    model: AdjustmentModel, culling: CullingState, replacing existing: String?
  ) throws -> String {
    let metadata = existing.map(XMPParser.parseMetadata) ?? XmpMetadata()
    let passthrough = existing.map(XMPParser.parsePassthrough) ?? .empty
    let xml =
      metadata.isEmpty
      ? XMPSerializer.serialize(model: model, culling: culling, passthrough: passthrough)
      : XMPSerializer.serialize(
        model: model, culling: culling, metadata: metadata, passthrough: passthrough)
    guard let workflow = try existing.flatMap(WorkflowSidecarCore.read) else { return xml }
    return try WorkflowSidecarCore.embed(workflow, in: xml)
  }

  private func save(
    model: AdjustmentModel, culling: CullingState, recording action: Action?
  ) throws {
    let current = try stored()
    let incoming = try document(model: model, culling: culling, replacing: current)
    let base = try staleBase(current)
    let nowMs = UInt64(Date().timeIntervalSince1970 * 1000)
    let merged =
      try base.map {
        try WorkflowSidecarCore.reconcile(
          base: $0, current: current ?? "", incoming: incoming, nowMs: nowMs)
      } ?? incoming
    let final =
      try action.map { action in
        try WorkflowSidecarCore.commit(
          WorkflowHistoryEntry(
            id: UUID().uuidString.lowercased(), createdAtMs: nowMs,
            action: action.name, label: action.label,
            parentId: try WorkflowSidecarCore.headId(
              xmp: merged, variantId: WorkflowContract.primaryVariantID),
            writer: WorkflowContract.appleWriter,
            adjustmentXmp: try WorkflowSidecarCore.checkpoint(xmp: merged)),
          in: merged)
      } ?? merged
    try store(final)
    guard base != nil, reconciled.hasSubscribers else {
      observed = .document(final)
      staged = nil
      return
    }
    // Until the editor confirms the merge, its model is still the document
    // it asked to save, so that is what its next save is compared against.
    observed = .document(incoming)
    staged = Staged(published: final)
    reconciled.publish(ReconciledSidecar(xml: final, model: model, culling: culling))
  }

  /// The document a save must be merged from, or `nil` when the file is
  /// still what the editor read. A file that appeared since an absent read
  /// is merged from an empty base.
  private func staleBase(_ current: String?) throws -> String? {
    guard case .document(let represented) = observed, current != represented else { return nil }
    guard let current else { throw XMPStoreError.externalConflict(sidecarURL) }
    return try WorkflowSidecarCore.holdSameAdjustments(current, represented)
      ? nil : represented ?? ""
  }

  // MARK: SidecarStoreProtocol

  public func load() async throws -> (AdjustmentModel, CullingState) {
    try await loadIfPresent() ?? (.default, CullingState())
  }

  public func loadIfPresent() async throws -> (AdjustmentModel, CullingState)? {
    let current = try stored()
    observed = .document(current)
    staged = nil
    return try current.map { try XMPParser.parse($0) }
  }

  public func update(model: AdjustmentModel, culling: CullingState) async {
    do {
      try save(model: model, culling: culling, recording: nil)
    } catch {
      failures.continuation.yield(error)
    }
  }

  public func flush() async {}

  public func writeConfirmed(model: AdjustmentModel, culling: CullingState) async throws {
    try save(model: model, culling: culling, recording: nil)
  }

  public func errors() async -> AsyncStream<Error> { failures.stream }

  public func commitSemantic(
    model: AdjustmentModel, culling: CullingState, action: String, label: String
  ) async throws {
    try save(model: model, culling: culling, recording: Action(name: action, label: label))
  }

  // MARK: ReconcilingSidecarStoreProtocol

  public func reconciliations() async -> AsyncStream<ReconciledSidecar> { reconciled.subscribe() }

  public func confirmAdoption(of xml: String) async {
    guard staged?.published == xml else { return }
    observed = .document(xml)
    staged = nil
  }

  // MARK: WorkflowSidecarStoreProtocol

  public func readWorkflowXML() async throws -> String? { try stored() }

  public func publishWorkflow(_ command: WorkflowPublication) async throws -> String {
    let current = try stored()
    let output = try command.output(current: current)
    guard try output == current || command.acknowledged(in: output) else {
      throw WorkflowSidecarError(message: "The server did not keep this checkpoint action.")
    }
    try store(output)
    observed = .document(output)
    staged = nil
    return output
  }

  // MARK: WorkflowVariantSidecarStoreProtocol

  public func listWorkflowVariants() async throws -> [WorkflowVariantSidecar] {
    let primary = WorkflowContract.primaryVariantID
    let current = try stored()
    return [
      WorkflowVariantSidecar(
        variantId: primary, filename: sidecarURL.lastPathComponent,
        workflow: try current.flatMap {
          try WorkflowSidecarCore.variantWorkflow(xmp: $0, variantId: primary)
        },
        exists: current != nil)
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
    return WorkflowVariantBinding(writer: self, sidecarURL: sidecarURL)
  }
}
