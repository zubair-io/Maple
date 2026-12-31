import Foundation

/// Editor persistence for an Immich photo (#6259): the filesystem writer on a
/// local working copy, kept in step with Immich by `ImmichEditSync`. Workflow
/// variants stay on this device; the primary sidecar and rating sync.
public actor ImmichSidecarStore: WorkflowSidecarStoreProtocol {
  let writer: XMPSidecarStore
  private let sync: ImmichEditSync
  private var initialPull: Task<Void, Error>?
  private var subscribers: [UInt64: AsyncStream<Error>.Continuation] = [:]
  private var nextSubscriberID: UInt64 = 0

  public init(server: URL, assetID: String, client: ImmichClient, root: URL, listedRating: Int?? = nil) {
    let sidecarURL = Self.sidecarURL(server: server, assetID: assetID, root: root)
    // The writer stages saves beside the file, so the server's folder must exist before the first one.
    try? FileManager.default.createDirectory(
      at: sidecarURL.deletingLastPathComponent(), withIntermediateDirectories: true)
    let sync = ImmichEditSync(
      client: client, assetID: assetID, sidecarURL: sidecarURL, listedRating: listedRating)
    self.sync = sync
    self.writer = XMPSidecarStore(
      sidecarURL: sidecarURL, afterPublication: { sync.publicationFinished() })
  }

  public init(server: URL, assetID: String, client: ImmichClient, listedRating: Int?? = nil) throws {
    self.init(
      server: server, assetID: assetID, client: client, root: try Self.defaultRoot(),
      listedRating: listedRating)
  }

  public static func defaultRoot() throws -> URL {
    let root = try FileManager.default
      .url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
      .appendingPathComponent("ImmichSidecars", isDirectory: true)
    try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
    return root
  }

  static func sidecarURL(server: URL, assetID: String, root: URL) -> URL {
    let serverFolder = String(
      server.absoluteString.map { $0.isLetter || $0.isNumber || $0 == "-" || $0 == "." ? $0 : "_" })
    return root.appendingPathComponent(serverFolder, isDirectory: true)
      .appendingPathComponent("\(assetID).xmp")
  }

  public func load() async throws -> (AdjustmentModel, CullingState) {
    try await loadIfPresent() ?? (.default, CullingState())
  }

  public func loadIfPresent() async throws -> (AdjustmentModel, CullingState)? {
    let pull =
      initialPull
      ?? Task { [sync, writer] in
        await sync.onError { [weak self] error in Task { await self?.broadcast(error) } }
        await sync.publish(through: writer)
        try await sync.pull()
      }
    initialPull = pull
    // Every reader waits for the same pull, so none reads the file before Immich's copy lands.
    do {
      try await pull.value
    } catch {
      initialPull = nil
      throw error
    }
    return try await writer.loadIfPresent()
  }

  public func discardLoaded() async { await writer.discardLoaded() }

  public func update(model: AdjustmentModel, culling: CullingState) async {
    await writer.update(model: model, culling: culling)
  }

  public func update(model: AdjustmentModel, culling: CullingState, metadata: XmpMetadata) async {
    await writer.update(model: model, culling: culling, metadata: metadata)
  }

  public func flush() async {
    await writer.flush()
    await sync.schedulePush()
    await sync.drain()
  }

  public func writeConfirmed(model: AdjustmentModel, culling: CullingState) async throws {
    try await writer.writeConfirmed(model: model, culling: culling)
    await sync.schedulePush()
    await sync.drain()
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

  public func errors() async -> AsyncStream<Error> {
    let id = nextSubscriberID
    nextSubscriberID &+= 1
    let local = await writer.errors()
    return AsyncStream { continuation in
      subscribers[id] = continuation
      let forward = Task {
        for await error in local { continuation.yield(error) }
      }
      continuation.onTermination = { [weak self] _ in
        forward.cancel()
        Task { await self?.removeSubscriber(id) }
      }
    }
  }

  private func removeSubscriber(_ id: UInt64) {
    subscribers.removeValue(forKey: id)
  }

  private func broadcast(_ error: Error) {
    subscribers.values.forEach { $0.yield(error) }
  }
}

extension ImmichSidecarStore: CullingOnlySidecarStoreProtocol {
  /// True while the local file is still the rating-only seed taken from Immich.
  public func holdsOnlyCulling() async -> Bool {
    let xml = try? String(contentsOf: writer.sidecarURL, encoding: .utf8)
    return xml.map(ImmichRating.isSeed) ?? false
  }
}

extension ImmichSidecarStore: ReconcilingSidecarStoreProtocol {
  public func reconciliations() async -> AsyncStream<ReconciledSidecar> {
    await writer.reconciliations()
  }

  public func confirmAdoption(of xml: String) async { await writer.confirmAdoption(of: xml) }
}

extension ImmichSidecarStore: WorkflowVariantSidecarStoreProtocol {
  public func listWorkflowVariants() async throws -> [WorkflowVariantSidecar] {
    try await writer.listWorkflowVariants()
  }

  public func createWorkflowVariant(_ record: SidecarWorkflow, sourceVariantId: String) async throws {
    try await writer.createWorkflowVariant(record, sourceVariantId: sourceVariantId)
  }

  /// The primary stays bound to this store, so its saves keep their Immich push and drain.
  public func bindWorkflowVariant(_ variantId: String) async throws -> WorkflowVariantBinding {
    let binding = try await writer.bindWorkflowVariant(variantId)
    guard variantId == WorkflowContract.primaryVariantID else { return binding }
    return WorkflowVariantBinding(writer: self, sidecarURL: binding.sidecarURL)
  }
}
