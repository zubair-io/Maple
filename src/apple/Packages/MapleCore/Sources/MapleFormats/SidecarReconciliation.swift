// A sidecar publication that merged an outside edit the live editor does not hold yet (#4983).
import Foundation

/// The merged document a store published, with the model and culling the editor
/// saved that produced it. The editor adopts `xml` and confirms it back to the
/// store; until then the store keeps merging later saves against the document
/// the editor's model still represents, so a stale model never reverts the merge.
public struct ReconciledSidecar: Equatable, Sendable {
  public let xml: String
  public let model: AdjustmentModel
  public let culling: CullingState

  public init(xml: String, model: AdjustmentModel, culling: CullingState) {
    self.xml = xml
    self.model = model
    self.culling = culling
  }
}

/// Stores that merge a stale save onto the current document instead of refusing it.
public protocol ReconcilingSidecarStoreProtocol: SidecarStoreProtocol {
  func reconciliations() async -> AsyncStream<ReconciledSidecar>
  /// The editor now shows `xml`: later saves are based on it.
  func confirmAdoption(of xml: String) async
  /// The sidecar as it is now, after something else replaced the one this
  /// store's saves are based on; `nil` when nothing did, or while an edit waits
  /// to be saved. The editor shows it and confirms it like a merge. Until then,
  /// saves are still based on the document `model` and `culling` represent.
  func readReplacement(showing model: AdjustmentModel, culling: CullingState) async throws
    -> SidecarReplacement?
}

extension ReconcilingSidecarStoreProtocol {
  /// Without it the editor keeps showing what it loaded, and its next save merges.
  public func readReplacement(showing model: AdjustmentModel, culling: CullingState) async throws
    -> SidecarReplacement?
  { nil }
}

/// A sidecar something else wrote while the editor was open on the one before.
public struct SidecarReplacement: Equatable, Sendable {
  public let document: ReconciledSidecar
  /// Whether it holds other adjustments than the document it replaced. When it
  /// does not, the editor keeps its own: they may hold what no sidecar says,
  /// such as the as-shot white balance of a photo without one.
  public let changesAdjustments: Bool

  public init(
    xml: String, replacing previous: String?, showing model: AdjustmentModel,
    culling: CullingState
  ) throws {
    document = ReconciledSidecar(xml: xml, model: model, culling: culling)
    let before = try previous.map { try XMPParser.parse($0).0 } ?? .default
    changesAdjustments = try XMPParser.parse(xml).0 != before
  }
}

/// A store whose queued debounced write can be dropped, without publishing it, ahead of a
/// confirmed write that supersedes it.
package protocol AdoptionSettlingStore: ReconcilingSidecarStoreProtocol, WorkflowSidecarStoreProtocol {
  /// The confirmed write with the IPTC/EXIF block, without queueing a debounced write that
  /// could publish ahead of it.
  func writeConfirmed(model: AdjustmentModel, culling: CullingState, metadata: XmpMetadata)
    async throws

  /// Stops the debounce timer without publishing, so the queued model and culling stay in
  /// the store until the confirmed write replaces them. Waits for a write already running
  /// and returns the merge still waiting for the editor to adopt.
  func settleForConfirmedWrite() async -> ReconciledSidecar?

  /// The sidecar text on disk, read without publishing the queued edit first.
  func unsettledSidecarXML() async throws -> String?
}

/// Fan-out of reconciled publications, owned by the publishing actor.
public final class SidecarReconciliationHub: @unchecked Sendable {
  private let lock = NSLock()
  private var subscribers: [UInt64: AsyncStream<ReconciledSidecar>.Continuation] = [:]
  private var nextID: UInt64 = 0

  public init() {}

  public func subscribe() -> AsyncStream<ReconciledSidecar> {
    AsyncStream { continuation in
      let id = register(continuation)
      continuation.onTermination = { [weak self] _ in self?.remove(id) }
    }
  }

  private func register(_ continuation: AsyncStream<ReconciledSidecar>.Continuation) -> UInt64 {
    lock.withLock {
      let id = nextID
      nextID &+= 1
      subscribers[id] = continuation
      return id
    }
  }

  private func remove(_ id: UInt64) {
    lock.withLock { _ = subscribers.removeValue(forKey: id) }
  }

  public var hasSubscribers: Bool { lock.withLock { !subscribers.isEmpty } }

  public func publish(_ document: ReconciledSidecar) {
    let current = lock.withLock { Array(subscribers.values) }
    for continuation in current { continuation.yield(document) }
  }
}

/// A merge published for the editor to adopt, and the document its model
/// still represents until it does.
struct PendingAdoption: Equatable, Sendable {
  let represented: String
  let document: ReconciledSidecar
}

/// The merge a store has published and is waiting for the editor to confirm.
package struct StagedAdoption: Equatable, Sendable {
  package let published: String
  package let document: ReconciledSidecar

  package init(published: String, document: ReconciledSidecar) {
    self.published = published
    self.document = document
  }
}
