extension EditSession {
  static func authoredModel(
    _ model: AdjustmentModel, from store: any SidecarStoreProtocol
  ) async -> AdjustmentModel? {
    guard let cullingOnly = store as? any CullingOnlySidecarStoreProtocol,
      await cullingOnly.holdsOnlyCulling()
    else { return model }
    return nil
  }
}
