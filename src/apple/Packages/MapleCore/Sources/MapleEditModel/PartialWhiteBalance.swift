import Foundation

/// Imported axis presence and original coordinates (#3434). Both axes absent is
/// name-only Auto (#4669): As Shot until the shared RAW estimator's pair is
/// resolved off the first frame. Value semantics let undo restore the intent.
/// Serialization uses existing Temperature/Tint/scale fields.
public struct PartialWhiteBalance: Codable, Sendable, Equatable, Hashable {
  public let temperature: Double?
  public let tint: Double?
  public let version: Int
  /// Cold core resolution, carried by undo but never serialized to XMP.
  package var resolvedTarget: ResolvedWhiteBalance? = nil

  /// Name-only imported Auto whose estimator pair is not known yet (#4669).
  package var isUnresolvedAuto: Bool { temperature == nil && tint == nil && resolvedTarget == nil }

  package init(
    temperature: Double?, tint: Double?, version: Int, resolvedTarget: ResolvedWhiteBalance? = nil
  ) {
    self.temperature = temperature
    self.tint = tint
    self.version = version
    self.resolvedTarget = resolvedTarget
  }
}

package struct ResolvedWhiteBalance: Codable, Sendable, Equatable, Hashable {
  package let temperature: Double
  package let tint: Double

  package init(temperature: Double, tint: Double) {
    self.temperature = temperature
    self.tint = tint
  }
}
