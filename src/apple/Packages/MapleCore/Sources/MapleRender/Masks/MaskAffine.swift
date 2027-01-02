// MaskAffine.swift — the map from a cropped picture's normalized coordinates
// to the full frame's (#355).
//
// raw-core evaluates every mask in FULL-FRAME normalized coordinates, and
// every render path hands it the stack unmapped. The mask overlay draws on the
// cropped picture, so `MaskProjection` places its handles through this map.

import CoreGraphics
import Foundation

/// A 2-D affine map `p = M p′ + o` with `M = [[a, c], [b, d]]` — the same
/// member convention as `CGAffineTransform` (`x = a·x′ + c·y′ + tx`,
/// `y = b·x′ + d·y′ + ty`).
public struct MaskAffine: Equatable, Hashable, Sendable {
  public var a: Double
  public var b: Double
  public var c: Double
  public var d: Double
  public var tx: Double
  public var ty: Double

  public init(a: Double, b: Double, c: Double, d: Double, tx: Double, ty: Double) {
    self.a = a
    self.b = b
    self.c = c
    self.d = d
    self.tx = tx
    self.ty = ty
  }

  public static let identity = MaskAffine(a: 1, b: 0, c: 0, d: 1, tx: 0, ty: 0)

  public var isIdentity: Bool { self == .identity }

  public func apply(_ p: MaskPoint) -> MaskPoint {
    MaskPoint(x: a * p.x + c * p.y + tx, y: b * p.x + d * p.y + ty)
  }

  /// The map from a cropped buffer's normalized coordinates to the full
  /// frame's, for `crop` applied to an image of `nativeSize` oriented
  /// pixels — identity when the crop doesn't apply or the size is unknown.
  ///
  /// Derived by pushing the crop-space origin and unit vectors through
  /// `WhiteBalancePickGeometry.uncroppedPoint`, the inverse of
  /// `CropImageStage.apply`'s own geometry (the canonical integer crop rect
  /// rounded against `nativeSize`, cut from the frame rotated clockwise
  /// about its centre by the straighten angle). Sharing that one function
  /// is what keeps the mask placement, the WB picker and the crop stage
  /// from drifting; the pixel-space rotation — anisotropic in normalized
  /// space on a non-square image — is captured exactly rather than
  /// approximated.
  public static func cropToFullFrame(_ crop: Crop, nativeSize: CGSize) -> MaskAffine {
    guard CropImageStage.shouldApply(crop),
      nativeSize.width > 0, nativeSize.height > 0,
      nativeSize.width.isFinite, nativeSize.height.isFinite
    else { return .identity }
    let map: (Double, Double) -> MaskPoint = { u, v in
      let p = WhiteBalancePickGeometry.uncroppedPoint(
        x: CGFloat(u), y: CGFloat(v), nativeSize: nativeSize, crop: crop)
      return MaskPoint(x: Double(p.x), y: Double(p.y))
    }
    let origin = map(0, 0)
    let unitX = map(1, 0)
    let unitY = map(0, 1)
    return MaskAffine(
      a: unitX.x - origin.x, b: unitX.y - origin.y,
      c: unitY.x - origin.x, d: unitY.y - origin.y,
      tx: origin.x, ty: origin.y)
  }
}
