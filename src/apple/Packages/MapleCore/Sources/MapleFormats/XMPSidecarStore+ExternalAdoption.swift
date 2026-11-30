extension XMPSidecarStore {
  /// Publishes a document that replaced this sidecar elsewhere, such as a newer
  /// Immich copy pulled after the editor opened (#6259). An open editor adopts it
  /// exactly like a merged save; until it does, later saves merge against what it shows.
  package func publishReplacement(_ xml: String) throws {
    guard let shown = cached, let represented = observedSidecarXML,
      reconciliationHub.hasSubscribers
    else {
      try publishSidecarXML(xml, at: sidecarURL, durable: true)
      cached = try? XMPParser.parse(xml)
      return
    }
    let document = ReconciledSidecar(xml: xml, model: shown.0, culling: shown.1)
    try publishSidecarXML(
      xml, at: sidecarURL, durable: true,
      adoption: PendingAdoption(represented: represented, document: document))
  }
}
