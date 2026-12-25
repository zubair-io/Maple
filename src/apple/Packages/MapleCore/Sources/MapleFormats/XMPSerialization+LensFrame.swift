// XMPSerialization+LensFrame.swift: `papp:LensFrameVersion` (#6836), the framing
// of a lens-corrected picture. `1` keeps the sensor's frame, whose corrected
// edges can repeat; `2` zooms in just enough to hide them. Mirrors raw-core's
// `LensFrame`.

import Foundation
import MapleEditModel

/// What a sidecar says about the framing its edits were placed on.
struct LensFrameStamp {
  static let key = "papp:LensFrameVersion"
  /// Edits raw-core places on the picture that this app only carries through.
  private static let placedLists: Set<String> = [
    "papp:InpaintRemovals", "papp:LocalAdjustments",
  ]

  private var version: String?
  private var carriesPlacedEdits = false

  mutating func read(_ attributes: [String: String]) {
    if let stamp = attributes[Self.key] { version = stamp }
    if attributes.contains(where: Self.placesEdits) { carriesPlacedEdits = true }
  }

  /// Maple stamps every sidecar with placed edits, so an unstamped one that has
  /// some was placed on the sensor's frame.
  func isLegacy(_ model: AdjustmentModel, mapleAuthored: Bool) -> Bool? {
    let unstamped =
      version == nil && mapleAuthored && (carriesPlacedEdits || Self.placesEdits(model))
    return version == "1" || unstamped ? true : nil
  }

  static func placesEdits(_ model: AdjustmentModel) -> Bool {
    !model.crop.isIdentity || !model.localAdjustments.isEmpty || !model.retouchSpots.isEmpty
  }

  static func placesEdits(_ passthrough: XMPPassthrough) -> Bool {
    passthrough.unknownAttributes.contains { placesEdits(key: $0.name, value: $0.value) }
  }

  private static func placesEdits(key: String, value: String) -> Bool {
    placedLists.contains(key) && value.trimmingCharacters(in: .whitespaces) != "[]"
  }
}

extension XMPSerializer {
  static func _lensFrameAttrs(
    model: AdjustmentModel, passthrough: XMPPassthrough
  ) -> [(String, String)] {
    if model.lensFrameIsLegacy == true { return [(LensFrameStamp.key, "1")] }
    let placed = LensFrameStamp.placesEdits(model) || LensFrameStamp.placesEdits(passthrough)
    return placed ? [(LensFrameStamp.key, "2")] : []
  }
}
