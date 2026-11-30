import Foundation

extension PhotoKitSidecarStore: WorkflowVariantSidecarStoreProtocol {
  public func listWorkflowVariants() async throws -> [WorkflowVariantSidecar] {
    try await writer.listWorkflowVariants()
  }
  public func createWorkflowVariant(_ record: SidecarWorkflow, sourceVariantId: String) async throws
  {
    try await writer.createWorkflowVariant(record, sourceVariantId: sourceVariantId)
  }
  public func bindWorkflowVariant(_ variantId: String) async throws -> WorkflowVariantBinding {
    try await writer.bindWorkflowVariant(variantId)
  }
}
