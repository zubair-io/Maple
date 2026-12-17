import CoreImage
import Foundation
import RawPipeline

extension PipelineRenderer {
  /// Canonical layer coverage at the scene-linear layer input, before the
  /// display/Auto/film tail. RGB is retained for pixel-output qualification.
  package static func agentScopeFrame(
    pixels: [Float], width: Int, height: Int, params: MapleAdjustmentParams,
    layer: Int32, noiseProfile: [Float]?, localAdjustments: [LocalAdjustment], profileLUT: CIFilter?
  ) throws -> (pixels: [Float], cube: CIFilter?) {
    guard width > 0, height > 0, width <= 4096, height <= 4096,
      pixels.count == width * height * 4
    else {
      throw PipelineError.renderFailed(code: -1, message: "Invalid scope scene buffer.")
    }
    let plan = ImageEditPipeline.DisplayEncodePlan.resolve(
      requested: .srgb, profileLUT: profileLUT, richness: Double(params.richness))
    var output = [Float](repeating: 0, count: pixels.count)
    let rc = withChainPointers(
      params, noiseProfile: noiseProfile,
      localAdjustments: localAdjustments
    ) { bound in
      var bound = bound
      // Scope alpha is coverage. Apply Auto and Richness to RGB only, exactly once.
      if plan.autoLattice != nil { bound.richness = 0 }
      return pixels.withUnsafeBufferPointer { input in
        output.withUnsafeMutableBufferPointer { result in
          maple_apply_chain_scope_rgba_f32(
            input.baseAddress, UInt(input.count),
            UInt32(width), UInt32(height), &bound, layer, result.baseAddress)
        }
      }
    }
    guard rc == 0 else {
      throw PipelineError.renderFailed(
        code: Int(rc),
        message:
          maple_last_error().map { String(cString: $0) } ?? "Canonical scope coverage failed.")
    }
    if let lattice = plan.autoLattice {
      let status = lattice.rgb.withUnsafeBufferPointer { lut in
        output.withUnsafeMutableBufferPointer { rgba in
          maple_apply_display_lut_richness_rgba_f32(
            rgba.baseAddress, UInt(rgba.count), lut.baseAddress, UInt(lut.count),
            UInt32(lattice.dimension), params.richness)
        }
      }
      guard status == 0 else {
        throw PipelineError.renderFailed(
          code: Int(status),
          message: maple_last_error().map { String(cString: $0) } ?? "Scope Auto encode failed.")
      }
    }
    return (output, plan.cube)
  }
}
