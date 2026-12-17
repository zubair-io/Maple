// FilmLookCube.swift — bakes a resolved film-look lattice into a
// `CIColorCubeWithColorSpace` filter for the CPU/CIImage render chain
// (epic #2683, closing the #2713 CPU-fallback gap for the interactive
// canvas).
//
// `raw-core`'s `film_look::apply` (raw-pipeline/raw-core/src/stages/
// film_look.rs) runs on `DisplayLinearRec2020`: it converts each pixel to
// linear sRGB, gamma-encodes into the lattice's own domain, tetrahedrally
// samples the baked `.mlut`, decodes back to linear sRGB, converts back to
// Rec.2020, and blends the ORIGINAL (linear) pixel toward that result by
// `strength / 100`.
//
// `EditSession+Render.swift`'s CPU fallback chain
// (`ImageEditPipeline.processSceneLinear`) does not have that stage
// available to it — the FFI struct it drives has no film-look field
// (#2713) — but its OUTPUT is already the final display-encoded sRGB
// `CIImage` (`encodeDisplayViaFFI`'s result). Since #3190 made that encode
// P3-capable (honoring `CanvasColorSpace.current` for `Profile::Neutral`,
// and for Auto since #4741),
// every call site that composites this cube afterward passes
// `targetPrimariesOverride: .srgb` to `processSceneLinear` /
// `processSceneLinearNonRaw` whenever a look is active, so the encode
// stays pinned to sRGB — exactly the domain a `.mlut` lattice is baked in
// — regardless of the canvas setting. That means the lattice can be
// applied directly as a Core Image color cube on that output, without
// reimplementing raw-core's Rec.2020⇄sRGB round-trip in Swift — trading
// raw-core's LINEAR-domain strength blend for one baked into the CUBE
// DATA itself (`identity.lerp(film, strength/100)` per node, in the
// gamma-encoded domain). Core Image's own tri-linear cube interpolation
// (vs. raw-core's tetrahedral `tetra_sample`) and the linear-vs-encoded
// blend domain both introduce divergence from the reference — MEASURED
// (not asserted) by `FilmLookCubeDivergenceTests`, which composites this
// exact filter on top of a `maple-cli`-rendered no-film PNG and diffs
// against `maple_render_file_with_film`'s exact output for the same look:
// on `test_0005.RAF` / `color_negative_kodak_portra_400`, mean ΔE2000 =
// 0.39 (strength 100) / 0.52 (strength 50), max = 2.87 / 2.88 — see that
// test file for the full numbers and methodology. Acceptable for this
// interactive display path; a RAW export
// (`EditSession+FilmExport.swift`) stays bit-exact via
// `maple_render_file_with_film` instead of this cube. A non-RAW export
// (#2713) has no RAW-only FFI entry to fall back to, so it composites this
// same cube on the CIImage-graph export result
// (`EditSession+RenderHelpers.swift`'s `renderForExport()`) — the same
// approximation as the interactive path, at export resolution.
//
// Cost: baking a 33-node cube is a ~36k-iteration scalar loop (well under
// 1ms) — cheap enough to rebuild on every render tick with no caching.

import CoreImage
import Foundation
import RawPipeline

package struct FilmLookCube: Sendable {
    package typealias Lattice = (data: [Float], size: Int, key: UInt32)
    private let lattice: Lattice?
    private let richness: Double
    package let active: Bool
    package let modelBeforeFilm: AdjustmentModel

    /// The CPU preview composites Film after Auto. Defer Richness only
    /// when a resolved film cube will apply it, keeping missing looks safe.
    package init(model: AdjustmentModel, lattice: Lattice?) {
        self.lattice = lattice
        active = lattice != nil && model.filmStrength > 0
        richness = active ? model.richness : 0
        var before = model
        if active { before.richness = 0 }
        modelBeforeFilm = before
    }

    package func apply(to image: CIImage) -> CIImage {
        Self.apply(to: image, lattice: lattice, strengthPct: modelBeforeFilm.filmStrength,
                   richness: richness)
    }

    /// Apply `lattice` to `image`, blended toward identity by
    /// `strengthPct` (0...100). Returns `image` unchanged when there is no
    /// lattice, `strengthPct <= 0` (matching raw-core's identity
    /// short-circuit), or the cube filter can't be built — a missing/inert
    /// look must never fail a render.
    package static func apply(
        to image: CIImage,
        lattice: Lattice?,
        strengthPct: Double,
        richness: Double = 0
    ) -> CIImage {
        guard let lattice, strengthPct > 0,
              let filter = colorCubeFilter(size: lattice.size, film: lattice.data,
                                           strengthPct: strengthPct, richness: richness)
        else { return image }
        filter.setValue(image, forKey: kCIInputImageKey)
        return filter.outputImage ?? image
    }

    /// Builds the `CIColorCubeWithColorSpace` filter for one (lattice,
    /// strength) pair. `nil` on a malformed lattice (wrong element count
    /// for `size`, or `size <= 1` — degenerate, no interpolation possible).
    static func colorCubeFilter(
        size: Int, film: [Float], strengthPct: Double, richness: Double = 0
    ) -> CIFilter? {
        let n = size
        guard n > 1, film.count == n * n * n * 3 else { return nil }
        let t = Float(min(max(strengthPct / 100.0, 0.0), 1.0))
        let denom = Float(n - 1)

        // RGBA float table, node order `((b*n+g)*n+r)*4+component` —
        // matches `film.count`'s `*3` source layout (`maple_film_lut_decode`'s
        // documented ordering, same as `FilmLutStore`) with an appended
        // alpha=1 per node, which is what `CIColorCubeWithColorSpace` expects.
        var rgba = [Float](repeating: 0, count: n * n * n * 4)
        var srcIndex = 0
        var dstIndex = 0
        for b in 0..<n {
            let bf = Float(b) / denom
            for g in 0..<n {
                let gf = Float(g) / denom
                for r in 0..<n {
                    let rf = Float(r) / denom
                    rgba[dstIndex] = rf + (film[srcIndex] - rf) * t
                    rgba[dstIndex + 1] = gf + (film[srcIndex + 1] - gf) * t
                    rgba[dstIndex + 2] = bf + (film[srcIndex + 2] - bf) * t
                    rgba[dstIndex + 3] = 1
                    srcIndex += 3
                    dstIndex += 4
                }
            }
        }

        // Use the existing RGBA cube after strength blending. This keeps
        // one CoreImage pass, independent of the number of image pixels.
        if richness != 0 {
            let result = rgba.withUnsafeMutableBufferPointer { nodes in
                maple_apply_richness_rgba_f32(nodes.baseAddress, UInt(nodes.count), Float(richness))
            }
            guard result == 0 else { return nil }
        }
        guard let filter = CIFilter(name: "CIColorCubeWithColorSpace"),
              let colorSpace = CGColorSpace(name: CGColorSpace.sRGB)
        else { return nil }
        let data = rgba.withUnsafeBufferPointer { Data(buffer: $0) }
        filter.setValue(n, forKey: "inputCubeDimension")
        filter.setValue(data, forKey: "inputCubeData")
        filter.setValue(colorSpace, forKey: "inputColorSpace")
        return filter
    }
}
