import Foundation
import OSLog
import RawPipeline

// MARK: - MapleSceneLinearImageData

/// Pixel buffer returned by `PipelineRenderer.renderSceneLinear` and the
/// tile entries. Pixels are packed Rec.2020 RGBA, row-major, straight
/// (non-premultiplied) alpha (always 1.0).
///
/// Two precisions are carried by this struct depending on which FFI
/// entry produced it:
///
///   * **f32 RGBA, 16 B/px** — `renderSceneLinear*` (full + sized
///     variants). Migrated to f32 in #487 so the per-tick chain
///     consumes the scene buffer at full precision, removing the fp16
///     mantissa drop that produced visible banding near the AgX
///     shoulder when the buffer round-tripped through the legacy fp16
///     FFI. Caller wraps as `CIFormat.RGBAf`.
///   * **fp16 RGBA, 8 B/px** — `renderTile` + `decodePreviewTile`. The
///     tile FFI still returns fp16 (no `_f32` variant yet — tracked as
///     a follow-up to #487). Caller wraps as `CIFormat.RGBAh`.
///
/// `bytesPerPixel` is the discriminator; callers should never hard-code
/// it. The buffer is always row-major with `pixels.count ==
/// bytesPerPixel * width * height`.
public struct MapleSceneLinearImageData: Sendable {
  public let width: Int
  public let height: Int
  public let channels: Int  // always 4
  /// 16 for f32 RGBA (`renderSceneLinear*`), 8 for fp16 RGBA
  /// (`renderTile` / `decodePreviewTile`). Reflects the format of the
  /// underlying FFI entry — do not hard-code; route on this.
  public let bytesPerPixel: Int
  /// Packed RGBA bytes; `pixels.count == bytesPerPixel * width * height`.
  public let pixels: Data
  /// Per-camera noise profile from `RawImage::noise_profile` (PR #1709
  /// review fix). `nil` when the source DNG carries no NoiseLevelFunction
  /// tag; the per-tick chain falls back to the ISO-only estimate in that
  /// case. Forwarded to `MapleAdjustmentParams.noise_profile_ptr/len` so
  /// `maple_apply_scene_linear_chain_f32` can use it for adaptive NR.
  public let noiseProfile: [Float]?
  /// ISO speed from `RawImage::iso` (PR #1709 review fix). 0 when not
  /// available (the Rust chain substitutes 100 on its side). Forwarded to
  /// `MapleAdjustmentParams.iso`.
  public let iso: UInt32
  /// Decode-exported WB slider frame (#1781) — the calibration frame the
  /// develop chain interpreted the temperature/tint sliders in, plus its
  /// as-shot `(sceneCCT, asShotTint)` estimate. `nil` when the source
  /// carries no frame (fp16 tile path, `RawlerFallback` body, lossy
  /// LinearRaw). Forwarded to the per-tick chains' `wb_frame_*` fields
  /// and to `EditSession`'s As-Shot seeding.
  public let wbFrame: WbSliderFrame?
  /// Decode-exported auto-exposure gain (#1167/#2070) — the scalar the
  /// develop chain applied for `papp:AutoExposure="On"` (1.0 when AE is
  /// off, degenerate, or the source carries no export — the fp16 tile
  /// path, non-RAW). Mirrors `wbFrame`'s export contract but is never
  /// optional: the FFI buffer always carries a value (`1.0` is itself a
  /// meaningful no-op gain, not an absence marker). Forwarded to the
  /// AE-gain-aware tile FFI entry so a deep-zoom / native-detail tile
  /// reproduces the full-image AE brightness instead of omitting the
  /// stage.
  public let aeGain: Float
  /// Full-frame pre-AE scene anchor (#3601); NaN means this buffer has no export.
  public let whitesAnchorEv: Float
  public let nrSamplingScale: Float
  /// Where this oriented buffer's top-left sits on the export's chroma NR
  /// grid (#6246); only the parity matters, and only at native density.
  public let nrGridOrigin: SIMD2<Int32>
  /// Whether this RAW carries a parsed `OpcodeList3` at all
  /// (`RawImage::has_lens_corrections`, #2231) — `false` for the fp16
  /// tile paths (no export) and for any source with no `OpcodeList3` tag.
  /// The lens-correction inspector panel uses this to disable/hide
  /// itself when there is nothing for `lensProfileEnable`/
  /// `lensCorrection*` to scale.
  public let hasLensCorrections: Bool
  /// Whether the chromatic-aberration slider (`lensCorrectionCa`) is
  /// INERT on this RAW — no `WarpRectilinear` opcode, or every one
  /// carries a single coefficient set with no per-plane divergence
  /// (`RawImage::lens_correction_ca_inert`, #2231). `true` (inert) is
  /// also the default for the fp16 tile paths (no export) — matching
  /// `hasLensCorrections == false` there implying every scale is a
  /// no-op.
  public let lensCorrectionCaInert: Bool
  /// Whether the distortion slider (`lensCorrectionDistortion`) is
  /// INERT on this RAW — no `WarpRectilinear` opcode at all, e.g. a
  /// vignette-only source (`RawImage::lens_correction_distortion_inert`,
  /// #3189). `true` (inert) is also the default for the fp16 tile
  /// paths (no export) — matching `hasLensCorrections == false` there.
  public let lensCorrectionDistortionInert: Bool
  public let cameraSupport: RawCameraSupport?
  /// The sized capture decode's refine base (#5381); `nil` for every other path.
  public let captureBase: CaptureBase?

  public var pixelCount: Int { width * height }

  init(
    width: Int,
    height: Int,
    channels: Int,
    bytesPerPixel: Int,
    pixels: Data,
    noiseProfile: [Float]?,
    iso: UInt32,
    wbFrame: WbSliderFrame? = nil,
    aeGain: Float = 1.0,
    whitesAnchorEv: Float = .nan,
    nrSamplingScale: Float = 1,
    nrGridOrigin: SIMD2<Int32> = .zero,
    hasLensCorrections: Bool = false,
    lensCorrectionCaInert: Bool = true,
    lensCorrectionDistortionInert: Bool = true,
    cameraSupport: RawCameraSupport? = nil,
    captureBase: CaptureBase? = nil
  ) {
    self.captureBase = captureBase
    self.width = width
    self.height = height
    self.channels = channels
    self.bytesPerPixel = bytesPerPixel
    self.pixels = pixels
    self.noiseProfile = noiseProfile
    self.iso = iso
    self.wbFrame = wbFrame
    self.aeGain = aeGain
    self.whitesAnchorEv = whitesAnchorEv
    self.nrSamplingScale = nrSamplingScale
    self.nrGridOrigin = nrGridOrigin
    self.hasLensCorrections = hasLensCorrections
    self.lensCorrectionCaInert = lensCorrectionCaInert
    self.lensCorrectionDistortionInert = lensCorrectionDistortionInert
    self.cameraSupport = cameraSupport
  }
}
