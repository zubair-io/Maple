// EditorSeedStore.swift — the seed still for the open editor asset (#5755),
// written by the editor's seed loader outside the zoom host and read by the
// seed drawn inside its leaf.

import CoreGraphics
import Observation

@MainActor
@Observable
public final class EditorSeedStore {
  public private(set) var assetID: AssetRef.ID?
  public private(set) var image: CGImage?
  public private(set) var isDisplayPreview = false
  /// The still Preview was showing when it handed the photo over. It stays
  /// until the RAW is on screen, so the only change the user sees is the
  /// RAW arriving.
  private var isHandedOver = false
  /// The edits a handed-over still shows, if an earlier editor drew it.
  private var handedOverEdits: AdjustmentModel?

  public init() {}

  public func image(for id: AssetRef.ID) -> CGImage? {
    assetID == id ? image : nil
  }

  public func hasDisplayPreview(for id: AssetRef.ID) -> Bool {
    assetID == id && isDisplayPreview
  }

  public func developedFrom(for id: AssetRef.ID) -> AdjustmentModel? {
    assetID == id ? handedOverEdits : nil
  }

  /// Drop the previous asset's seed before loading this one's, so its
  /// thumbnail never flashes over the new photo. Repeating it for the same
  /// asset keeps what is already loaded.
  public func begin(_ id: AssetRef.ID) {
    guard assetID != id else { return }
    assetID = id
    image = nil
    isDisplayPreview = false
    isHandedOver = false
    handedOverEdits = nil
  }

  /// Show the still Preview handed over for `id`; no later load replaces it.
  public func adoptHandedOver(
    _ image: CGImage, for id: AssetRef.ID, isDisplayPreview: Bool,
    developedFrom edits: AdjustmentModel? = nil
  ) {
    begin(id)
    self.image = image
    self.isDisplayPreview = isDisplayPreview
    isHandedOver = true
    handedOverEdits = edits
  }

  /// A thumbnail arriving after the display preview does not replace it,
  /// nothing replaces a handed-over still, and a load for an asset no longer
  /// open is dropped.
  public func publish(_ image: CGImage, for id: AssetRef.ID, isDisplayPreview: Bool) {
    guard assetID == id, !isHandedOver, isDisplayPreview || !self.isDisplayPreview else { return }
    self.image = image
    self.isDisplayPreview = isDisplayPreview
  }
}
