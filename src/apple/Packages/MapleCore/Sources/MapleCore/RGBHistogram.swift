import Foundation

/// Three 256-bin arrays of unnormalised counts; the renderer normalises
/// per channel before drawing so a single hot bin doesn't flatten the rest.
public struct RGBHistogram: Equatable, Sendable {
  public let r: [Int]
  public let g: [Int]
  public let b: [Int]

  public init(r: [Int], g: [Int], b: [Int]) {
    self.r = r
    self.g = g
    self.b = b
  }
}
