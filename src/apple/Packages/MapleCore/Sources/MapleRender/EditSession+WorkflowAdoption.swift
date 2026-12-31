// Live adoption of a merged sidecar and the Undo/Redo ring rebuilt from the
// persisted history (#4983).
import Foundation

@MainActor
extension EditSession {
  func observeSidecarReconciliations() {
    sidecarReconciliationTask?.cancel()
    guard let store = sidecarStore as? any ReconcilingSidecarStoreProtocol else { return }
    sidecarReconciliationTask = Task { [weak self, store] in
      let stream = await store.reconciliations()
      for await document in stream {
        guard let self, !Task.isCancelled, self.sidecarStore === store else { return }
        _ = await self.adopt(document, from: store)
      }
    }
  }

  /// Lets a confirmed write that follows start from the document the model represents:
  /// the queued debounced write is dropped (the confirmed write supersedes it) and a merge
  /// it already published is adopted, waiting out an adoption another task has begun.
  package func settleSidecarAdoption(from store: any AdoptionSettlingStore) async {
    while let document = await store.settleForConfirmedWrite() {
      guard isShowing(document, from: store) else { return }
      guard await adopt(document, from: store) == .superseded else { return }
    }
  }

  /// Shows the sidecar something else wrote while this photo was open, and bases later
  /// saves on it. Unsaved edits are saved first and merge onto it. When it cannot be read
  /// the session keeps what it shows and what that is based on, so its next save merges.
  func adoptReplacedSidecar() async {
    guard let store = sidecarStore as? any ReconcilingSidecarStoreProtocol else { return }
    // An edit made during a pass needs another; a user who keeps editing is
    // served by the merge of their own saves.
    for _ in 0..<5 {
      guard (try? await flushPendingSidecarWriteConfirmed()) != nil, !Task.isCancelled,
        sidecarStore === store
      else { return }
      let replacement: SidecarReplacement?
      do {
        replacement = try await store.readReplacement(showing: model, culling: culling)
      } catch { return }
      if let replacement {
        let outcome = await adopt(
          replacement.document, from: store,
          keepingAdjustments: !replacement.changesAdjustments, announced: false)
        if outcome == .confirmed { return }
      } else if !hasUnconfirmedSidecarUpdate {
        return
      }
    }
  }

  enum AdoptionOutcome { case confirmed, abandoned, superseded }

  /// Show the merge a store published. It is applied exactly like a confirmed workflow
  /// restore (no save is scheduled), so the next save never reverts it with the stale
  /// model. An editor that moved on since the save keeps its newer edits; its next save
  /// merges again against the document its model still represents.
  private func adopt(
    _ document: ReconciledSidecar, from store: any ReconcilingSidecarStoreProtocol,
    keepingAdjustments: Bool = false, announced: Bool = true
  ) async -> AdoptionOutcome {
    await workflow.waitForIdle()
    await sidecarUpdateTask?.value
    guard isShowing(document, from: store) else { return .abandoned }
    let started = (sidecarUpdateGeneration, workflow.generation, transactions.nextID)
    if keepingAdjustments {
      guard let saved = try? XMPParser.parse(document.xml).1 else { return .abandoned }
      isHydratingInitialState = true
      culling = saved
      isHydratingInitialState = false
      if workflow.documentXmp != nil { try? workflow.adoptDocument(document.xml) }
      await store.confirmAdoption(of: document.xml)
      return .confirmed
    }
    guard let restored = try? await workflow.restoredState(document.xml, session: self) else {
      return .abandoned
    }
    guard isShowing(document, from: store) else {
      workflow.releaseRasters(restored.0)
      return .abandoned
    }
    guard started == (sidecarUpdateGeneration, workflow.generation, transactions.nextID) else {
      workflow.releaseRasters(restored.0)
      return .superseded
    }
    applyConfirmedWorkflowState(restored)
    if workflow.documentXmp != nil { try? workflow.adoptDocument(document.xml) }
    await store.confirmAdoption(of: document.xml)
    await rebuildUndoRing(from: document.xml, since: started.2)
    if announced { announcer.announce("Sidecar changed outside Maple was merged") }
    return .confirmed
  }

  private func isShowing(
    _ document: ReconciledSidecar, from store: any ReconcilingSidecarStoreProtocol
  ) -> Bool {
    !sidecarWritesDisabled && hasLoadedSidecar && sidecarStore === store
      && transactions.pending == nil && model == document.model && culling == document.culling
  }

  /// Rebuild the ring for a sidecar that already has history, once the editor has opened
  /// and the sidecar has loaded (whichever comes last calls this), unless an edit was made
  /// before the history could be read.
  func restoreUndoHistory() {
    guard hasLoadedSidecar, workflow.undoRestoreTask == nil,
      let writer = sidecarStore as? any WorkflowSidecarStoreProtocol,
      transactions.undoStack.isEmpty, transactions.redoStack.isEmpty
    else { return }
    let start = transactions.nextID
    workflow.undoRestoreTask = Task { [weak self] in
      guard let xml = try? await writer.readWorkflowXML(), let self else { return }
      await self.rebuildUndoRing(from: xml, since: start)
    }
  }

  /// Replace the ring with the one `xml`'s history folds to, unless an edit was
  /// recorded since `start` (its entries describe states the history lacks).
  func rebuildUndoRing(from xml: String, since start: UInt64) async {
    let variantId = workflow.selectedVariantId
    let cap = Self.undoStackCap
    let built = Task.detached(priority: .userInitiated) {
      try WorkflowUndoRing.make(xml: xml, variantId: variantId, cap: cap)
    }
    guard let ring = try? await built.value, !ring.undo.isEmpty || !ring.redo.isEmpty,
      transactions.nextID == start, transactions.pending == nil, hasLoadedSidecar,
      !sidecarWritesDisabled
    else { return }
    var next = transactions.nextID
    func transaction(_ step: WorkflowUndoStep) -> EditTransaction {
      next &+= 1
      return EditTransaction.workflow(
        id: next, description: step.description, before: step.before, after: step.after,
        checkpoint: step.checkpoint)
    }
    transactions.undoStack = ring.undo.map(transaction)
    transactions.redoStack = ring.redo.map(transaction).reversed()
    transactions.nextID = next
    lastCommittedTransaction = nil
  }
}
