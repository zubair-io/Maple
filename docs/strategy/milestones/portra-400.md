# Portra 400 · scene-referred film simulation

Design proposal · 15 December 2026 · [#6528](https://github.com/zubair-io/Maple/issues/6528)

## 1. What the photographer gets

Choose **Portra 400 · Simulation** under Film → Color Negative. Raising Exposure one stop doubles the light entering the simulated emulsion. Skin, gray and saturated patches can move along different colour trajectories. At 100% the fine texture changes with local exposure. A bright window can affect its dark surround to the extent measured on film. A pan, crop, undo or repeat export must reproduce the same realization.

The reference is fresh **35 mm Kodak Professional Portra 400, EI 400, normal C-41, one documented scanner and positive conversion**. Scanner, processing and format are part of the look. V1 makes no claim to reproduce every lab's Portra. A strong red rim like the tungsten demo is only appropriate if the Portra captures support it. The app demo motivates the experiment. The equations below are Maple design choices.

**Success means beating Maple's current Portra on unseen photographed scenes across exposure, and separately matching the texture of the real negative.** A lower colour error from the mean model alone is useful. A grain benefit requires its own evidence (§7). No calibration numbers or validation results are claimed here.

### Edit contract

- Keep the existing Portra entry and all old sidecars on the exact LUT path. Add a built-in, immutable ID `sim_portra_400_135_c41_v1` in the generated Film picker. Use `papp:FilmLook` and `papp:FilmStrength` per the [XMP contract](../../xmp-canonical-format.md). Persist the ID, strength and Film Grain setting together. Applying the look is one undoable edit. Existing unknown-ID passthrough and identity rendering apply on older clients.
- Strength 0 bypasses all simulation work bit-for-bit. At 100 use the full model. At intermediate strengths mix the baseline and simulated **display-linear Rec.2020** values immediately after their respective AgX evaluations, before display curves and grading. Each branch sees AgX once. Never apply the old Portra LUT on top. Leave explicit user Grain as an independent post-grade adjustment, default zero.
- Preserve the selected profile. Auto remains the default. Compute its existing fit from the original baseline and keep it fixed through film changes. Apply the normal profile tail once. Test Auto and Neutral separately. The absolute stock target uses Neutral for controlled fitting. The shipped Auto result must also clear the end-to-end gate.
- Use the existing Exposure and white balance edits. A scan brightness change is downstream of development and cannot substitute for Exposure. No new scan controls, microscope, capture mode, push/pull or additional stocks in v1.
- Require a scene-linear source for the new selection. Disable it with a reason on display-only sources lacking such a path. Resolve source capability consistently through picker, presets, paste, batch and headless export. Preserve incompatible incoming IDs, render identity with a visible unsupported-look diagnostic, and require explicit resolution before claiming a matching export.

### 1.1 Film Grain in the shipping editor

Show **Film Grain** directly under Film Strength when **Portra 400 · Simulation** is selected on Apple, Web and Windows. The slider runs from **0.00** to **2.92** in steps of **0.01**. Its centre detent, initial value and reset value are **1.46**. Give keyboard and accessibility controls the same range and announce the current value. Resetting Film Grain leaves Film Strength and the existing post-grade Grain controls unchanged.

The scale uses the approved Strong render as its reference. On `test_0003.CR2` at +2 EV, Neutral, 100% Film Strength, 1,024 px long edge, 20 µm spread, 15% grain chroma and seed zero, the 1.8× render measured 1.458 in 8-bit luma standard deviation against the smooth scan. The displayed 1.46 is a fixed reference value. Other scenes, exposures and output sizes retain their natural variation. Never normalize each photo to this reading.

Store the decimal slider value (0.00–2.92, default 1.46) as `papp:FilmGrain` in the versioned adjustment schema. Missing values resolve to 1.46 for this simulation. Preserve explicit zero. Ignore the field for legacy LUTs and other looks. Generate the range and default from Rust. A drag previews continuously and commits one undo step. Round-trip through sidecars, presets, copy/paste and batch export.

In Rust and matching WGSL, let D be the expected positive scan and C the colour-balanced, footprint-corrected scan at unit gain. Before AgX, evaluate `D + (1.8 × (setting / 1.46)) × (C − D)` in scene-linear RGB. Zero returns D, centre reproduces Strong, and maximum doubles the centre residual. Keep the same seed, site locations, dye spread and grain colour balance during a drag. Apply the existing overall Film Strength blend afterwards.

Test 0.00, 1.46 and 2.92 at full and partial Film Strength, plus bit-exact bypass at zero Film Strength. Check reset, undo, reopen, preview/export consistency and CPU/GPU parity. Verify the centre against the approved portrait and check shadow, skin, flat-field and highlight crops across the bracket. Report real-film agreement at the shipped default separately from any best-fit calibration.

## 2. Reference model

Use f32 linear Rec.2020 D65 at the last common scene boundary before AgX. Keep a float64 offline implementation for fitting and independent equation checks. Fit the full chain through the final output, including AgX. Do not insert a second display tone map. All coefficients, random tables and spatial kernels are fixed for a version.

### 2.1 Exposure in three records

Let x be the developed RGB value after the existing scene edits. For a pure exposure test expect x(e) = 2^e x(0) at the film input with other nonlinear edits bypassed. The renderer receives the already exposed x. Applying EV a second time is a bug.

For record c in red, green, blue, define relative exposure in units of the metered neutral:

```text
u_c = (M x)_c / (M [0.18, 0.18, 0.18])_c
q(u) = (u + sqrt(u² + 4 ε²)) / 2
h_c = q(u_c) / q(1)
```

M is a fitted 3×3 RGB-to-record matrix, each row normalized to sum to one with a positive neutral response. Use the rationalized q = 2ε² / (sqrt(u²+4ε²)−u) for u < 0 and a scaled hypot for large values. Choose ε below the measured usable exposure floor and test sensitivity to it. This smooth positive photon-rate approximation is local to the model. Never clamp scene RGB to [0,1]. Log slopes at the extremes must remain finite. A neutral 0.18 maps to h = 1. Doubling it adds approximately 0.30103 in log10 exposure above the floor.

Kodak's spectral sensitivities constrain M. For known spectral radiance L and stock sensitivity S, the ideal signal is proportional to ∫ L(λ) S_c(λ) dλ. Convert published log sensitivity to linear units before integration. Fit the RGB approximation on paired chart responses with measured illuminants and reflectances where available. RGB cannot distinguish spectra giving identical camera values. Report narrow-band lights separately. For film matching, lock the digital daylight white balance across illuminants and use the same baseline exposure calibration. An as-shot white balance that neutralizes tungsten would erase part of the effect before simulation.

### 2.2 Reflected exposure and colour spread

Map the uncropped film gate's long edge to 36 mm, with isotropic sampling. A 6000-pixel long edge gives 6 µm per source pixel. A square source thus represents a 36 mm square approximation. Keep that scale through crop and rotation. For output samples integrate over their footprint in the original gate.

```text
H_c(r) = h_c(r) + Σ_j R_cj [K_cj * h_j](r)
K_cj = Σ_k w_k G(σ_k)       Σ w_k = 1, w_k ≥ 0
z_c = log10(H_c / (1 + Σ_j R_cj))
```

R ≥ 0 is a return-light fraction. Begin with diagonal R and one normalized Gaussian per record, widths in µm. Normalize the truncated discrete kernel and extend the physical frame by reflection. The denominator anchors uniform neutrals. In a uniform field z = log10(h), so no bright outline can appear. Fit only the residual spread after measuring lens flare, direct image blur and scanner flare. Permit a second scale or cross-record return only with improved development-set edge profiles. Set unidentifiable terms to zero. An arbitrary brightness threshold would bias the apparent width as exposure changes.

Use separable convolution with halo support ceil(4σ / pixel pitch) on **both** sides for each pass, plus subsequent dye/scanner support. Include neighbouring source pixels outside the crop. Cropping a tile before gathering its halo creates seams.

### 2.3 Development and expected density

For a virtual grain population with sensitivity k and exposure H, a one-hit Poisson approximation gives P(develop) = 1 − exp(−kH). Real emulsions have a distribution of sensitivities and development effects. Fit an effective mixture in stops relative to metered gray:

```text
t_c = log2(10) z_c
p_ci(t) = 1 − exp(−ln(2) 2^(t − b_ci))
m_c(t) = Σ_i a_ci p_ci(t)           a_ci ≥ 0, Σ_i a_ci = 1
d̄_c = Dspan_c m_c
```

At b*ci stops the population is half developed. Fix an ordered grid of b values covering the measured wedge including both ends. Solve nonnegative weights with a smoothness penalty. Freeze the smallest grid meeting the development-set density tolerance. Use expm1 offline and tabulate bounded probabilities with defined asymptotic tails in Rust/WGSL. If a one-hit mixture systematically misses the toe, test a multi-hit probability 1 − exp(−λ) Σ*{j=0}^{n−1} λ^j/j! on development data, recalibrating b to the half-response. Record the selected model before opening the holdout.

d̄ is effective dye density above base plus fog. Red-sensitive records form cyan dye, green magenta, blue yellow. Fit positive spans and the base from actual unexposed and exposed strips. Status M measurements include dye overlap. Compare predicted densities through the measurement system, never equate each densitometer channel directly to pure dye mass.

### 2.4 Virtual grains and dye clouds

Reference algorithm for a small ROI or offline film tile:

1. Define stationary cells in film µm. Place N_ci effective sites per cell and population with deterministic subcell offsets. Derive independent uniform thresholds U from a versioned integer hash of signed global cell coordinates, record, population, site and stream. Fix the v1 seed per stock for reproducibility without adding XMP. This repeats texture across identically framed images. Measure cross-image pattern visibility before freezing v1.
2. At site s sample t_c and develop if U_s < p_ci(t_c). Reuse U when EV changes. A site's activation is monotonic. A new random seed on each frame would cause flicker.
3. Deposit each developed site's density through a nonnegative, unit-integral dye cloud kernel W_ci. Weight each site by Dspan_c a_ci A_cell/N_ci, where A_cell is the cell area in µm². Integrate over the sample footprint and divide by its area. Uniform patches recover d̄ in expectation. A cloud crosses tile boundaries and is evaluated from the same global sites by both tiles.
4. Prefer gather over unordered floating-point atomics. Use identical iteration order and unsigned wrapping hash arithmetic on CPU and GPU. Validate seed vectors, negative coordinates, high-resolution crops and orientation changes.

For independent equal sites in a uniform cell, B ~ Binomial(N,p). Before spatial filtering:

```text
E[B/N] = p
Var[B/N] = p(1−p)/N
Var[d_c] = Dspan_c² Σ_i a_ci² p_ci(1−p_ci)/N_ci
```

At p = 0.5 and N = 100 the developed fraction has standard deviation 0.05. At N = 400 it is 0.025. **Increasing site count at fixed area can make the image too smooth.** Fit effective counts and cloud widths to measured density variance and spatial power. The fitted count has no claim to be a literal crystal census. For linear filtering of independent equal-variance cells, variance scales by Σ W_j² for normalized discrete weights. Measure residual channel covariance after scanner mixing before adding correlated records.

### 2.5 Negative and scanner

For a wavelength-resolved offline model with dye absorption basis A, clear processed film density D_base, scanner lamp E and detector sensitivities Q:

```text
D(λ,r) = D_base(λ) + Σ_c A_c(λ) d_c(r)
T(λ,r) = 10^(−D(λ,r))
s_j(r) = ∫ E(λ) Q_j(λ) T(λ,r) dλ / ∫ E(λ) Q_j(λ) dλ
y_j = −log10( average_PSF(s_j) / s_clear,j )
x_film = 0.18 · 2^[ B (y − y_gray) + v ]
```

The PSF includes scanner optics and pixel integration. Average **transmission before taking the logarithm**. s_clear is measured through unexposed processed film, with dark current removed. The positive conversion uses a fitted 3×3 B in stops per density unit and a fixed balance offset v. Anchor gray at the target's measured value. Keep the output unbounded. Select a single global conversion for the reference scans using independent calibration targets and freeze it before fitting the simulation. Never auto-neutralize each bracket.

If scanner spectra are unavailable use a fitted effective three-channel density mixing matrix and measured clear-film transmissions. Normalize basis columns to remove scale ambiguity. Validate that approximation on colour patches. Keep scanner calibration independent of the candidate stock fit. A density of 1 passes 10% of incident light. Two equal regions of density 0 and 1 transmit 55% on average, giving density 0.260, versus 0.500 from averaging densities. This is how grain can shift mean colour after scanning. If measured curves already include grain averaging, fit the mean through this integration once to avoid double-counting it.

## 3. Maple integration

| Boundary          | Implementation contract                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Catalog and model | Extend the catalog generator and `maple-cli film-pack` ingestion so a built-in simulation survives regeneration without a fictitious .mlut. Discriminate built-in IDs before file lookup in every host. Keep old IDs, strength semantics and missing-LUT behavior. Source coefficients and lookup tables in raw-core, emit shared constants via codegen.                                                                                                                                    |
| CPU               | Add the reference stock stage in raw-core. Invoke it at the pre-AgX boundary in [display_prefix.rs](../../../src/raw-pipeline/raw-core/src/pipeline/render/display_prefix.rs), the [scene chain](../../../src/raw-pipeline/raw-core/src/pipeline/scene_linear_chain.rs) and its [f32 path](../../../src/raw-pipeline/raw-core/src/pipeline/scene_linear_chain/f32_chain.rs). Audit synthetic, tile, preview and export paths. Keep scene-only diagnostic outputs upstream of stock viewing. |
| GPU               | In raw-gpu wire matched WGSL passes into [full_chain.rs](../../../src/raw-pipeline/raw-gpu/src/full_chain.rs) and [live_chain.rs](../../../src/raw-pipeline/raw-gpu/src/live_chain.rs). Carry stock identity independently of film_lut_size. Pass full-frame transform, ROI, sampling footprint and halo extent. Use existing pass scheduling and reusable buffers.                                                                                                                         |
| Hosts             | Exercise Swift and Windows via raw-ffi, Angular via raw-wasm live and fallback, API via native render and CLI directly. Trace film ID propagation on thumbnail, saved preview, live editor, 1:1 tile and export. No platform-specific film math.                                                                                                                                                                                                                                            |
| Persistence       | Round-trip real XMP across readers, presets and undo. Include the versioned ID, strength and Film Grain in derivative invalidation. Review the [output version rule](../../pipeline.md#pipeline-output-version) and [cache keys](../../caching.md) on implementation. Keep previous versions renderable when shipping a new calibration.                                                                                                                                                                |

**Preview.** Precompute mean density, residual variance and scanner bias by exposure from the same frozen model. At reduced scale use the conditional expected response plus band-limited residual noise integrated for the footprint. Preserve the effect of small bright sources by summing linear exposure before the nonlinear response and testing downsampled highlight cases. Use full-resolution source tiles at detail zoom. If the approximation loses highlights, refine from the full-resolution source and enforce the preview gate below.

**Refine and export.** Run deterministic tiled development after Maple's 150 ms debounce. The explicit site model is the numerical oracle. A faster sampler may use inverse-binomial quantiles per cell with fixed uniform deviates and the same cloud kernels if it passes the statistical and exposure-sweep gates against the oracle. Use one production algorithm for refine and export across devices. Cancel obsolete generations between tiles and discard stale completions. Retry smaller tiles on memory pressure with identical coordinates. Fall back to the CPU model on unsupported GPU paths. Never silently substitute the LUT on failure.

**Budget.** At 100 MP one extra full-frame RGBA32F image costs 1.6 GB. Stream tiles and reuse scratch. Allocate outside the render loop. No extra WASM round trip per tick. Measure both partial and full strength since partial strength needs two view evaluations. Report peak memory, cancelled work, refine latency and export time on reference Apple hardware and WebGPU. No explicit site-count target overrides the [pipeline](../../pipeline.md) and [test](../../testing.md) contracts.

## 4. Building the real-film reference

Use [Kodak E-4050, pp. 3–4](https://kodakprofessional.com/sites/default/files/2025-07/e4050.pdf) for the C-41 gray-card check, characteristic curves, spectral sensitivity, dye-density curves and print grain data. Record edition, chart axes, stated illuminant and density standard. Digitize with two independent readings and retain uncertainty. A print grain index describes a specified enlargement and viewing condition. It cannot determine a scanner's noise spectrum or microscopic site count.

### Capture design

- Before shooting, register scene IDs, splits, exclusion rules, scanner settings and metrics. Use at least 12 fitting scenes, 6 development scenes and 12 blind scenes. Within each split cover neutral wedge and chart, varied skin tones, foliage and saturated textiles, sunlit highlights, tungsten interiors and high-contrast point lights. Include a held-out lighting setup, second film lot, independent C-41 run and second digital body. Keep every bracket, duplicate, crop and rescan of a setup in one split. Include common control strips across processing runs to identify drift.
- For every scene shoot film at −3, −2, −1, 0, +1, +2, +3, +4 EV relative to the incident-meter EI 400 exposure. This is 240 primary film frames before controls. Use fixed aperture and verified shutter or measured neutral attenuation. Keep within documented reciprocity conditions or identify the frame separately. Lock illumination, focus, field of view and viewpoint. Use the same lens where possible. Document flare and transmission differences. For moving subjects use synchronized capture or score stable patches only.
- Capture a low-noise, unclipped digital RAW bracket alongside each setup. Calibrate a fixed per-body baseline from a metered gray target. For the Exposure test choose one highlight-safe RAW covering the scored range and sweep Maple EV from that anchor. Separately render matched digital exposures to test the real camera workflow. Log clipped channels, noise floor and exclusions before scoring. Never count a reconstructed clipped highlight as measured film response.
- Supplement with a calibrated transmission step wedge extending beyond the bracket, unexposed processed film, dark and clear scanner controls, uniform fields at each stop and isolated red, green, blue and white sources on black. Include a slanted edge for scanner MTF and a size reference. Capture at least three independent film exposures per flat-field level and three scans per negative. Repeat key chart and point-light brackets on a second roll.
- Log emulsion lot, expiry/storage, lab, process run, chemistry control strip, camera/lens, measured EV, illuminant spectrum or description, neutral density, gate dimensions and registration points. Measure wedge densities with Status M if available. Kodak's normal red-filter gray-card density guidance is 0.77–0.87 under its specified conditions, including base. Flag deviations for process review. Scanner RGB is a separate measurement system.

### Scan and prepare

1. Archive linear, high-bit-depth transmission scans including film borders at fixed optical resolution, exposure and gain. Disable automatic levels, colour correction, sharpening, grain reduction and dust processing. Measure dark, flat, clear film and optical resolution. Repeat at higher sampling on a subset to check aliasing. If only lab positives are available, restrict conclusions to that lab's rendering.
2. Correct scanner dark and shading. Convert to transmittance and density. Register rescans before estimating scanner noise. For independent scans of one frame, half the variance or power spectrum of their difference estimates single-scan noise. For an average of k scans subtract that estimate divided by k in the same measurement domain. Flag fixed-pattern artefacts and negative residual estimates.
3. Freeze one independently profiled positive conversion, reference white, output gamut and transfer function. Save both density and positive targets. Register digital and film chart corners, mask dust and parallax, erode patch borders by registration uncertainty. Use identical resampling for colour scores. Measure grain on native unwarped flats in cycles/mm. Avoid resampling grain for pixel-wise comparisons.
4. Store checksums and a machine-readable manifest with scene, split, roll, run, frame, EV, RAW anchor, scan settings, calibration hashes, masks and crop coordinates. Keep originals read-only. Keep private portrait captures outside Git. Retain consented reduced references, statistics and reproducible recipes under the fixture policy.

## 5. Fitting and reproducibility

Fit in order so that a flexible scan transform cannot hide errors in the emulsion.

1. Calibrate the scanner dark, gain, PSF and dye-to-channel response independently. Fix the common gray exposure scale. Record which quantities are measured and which are effective fits.
2. Fit mean wedge densities and record sensitivities using constrained least squares. Refine against colour chart densities over EV. Fit one global scan transform to the independent reference conversion. Inspect signed residuals by channel, hue, EV and light.
3. Fit reflected-light kernels to normalized edge profiles after accounting for scanner and lens spread. Fit site counts, cloud widths and record covariance to corrected flat-field statistics. Recompute expected transmission and refit mean curves with the grain integration active.
4. Select complexity on development scenes. Freeze all parameters, code revision, seed algorithm, training manifest, reference recipe and thresholds. Score the blind scenes once. Any retuning requires a fresh blind set.

Use a robust loss on residuals divided by replicate uncertainty with a predeclared nonzero measurement floor. Average within each scene and EV first, then across scenes with equal weight. Include density, positive Lab, radial log power and edge profile terms with equal family weight after normalization. Penalize second differences of mixture weights. Publish fitted tables, units, uncertainty, failed cases and the exact command line with each calibration. Avoid quoting physical parameters where several fits explain the same measurements.

## 6. Numerical and product gates

All new tolerances below are **proposed engineering targets**, subject to a repeatability pilot before blind scoring. They are independent of existing Maple budgets. If repeatability cannot resolve a target, improve the experiment or report it as inconclusive. Include every failed stratum and sample count.

| Check              | Measurement and initial acceptance                                                                                                                                                                                                                                                                                                                                            |
| ------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Density            | Held-out wedge RMSE ≤ 0.05 density units per record across the usable scanner range. Monotonic response. Report toe and shoulder residuals separately.                                                                                                                                                                                                                        |
| Colour             | Compare mean linear patch RGB converted to Lab under the same D65 white using the shared CIEDE2000 implementation. For −2…+2 EV require scene-balanced mean ΔE00 ≤ 3 and p95 ≤ 6, skin mean ≤ 3. Report each EV, light and body, including extremes. Track signed channel bias.                                                                                               |
| Exposure behaviour | For adjacent steps compare the candidate and reference vectors of change in Lab. Require RMS Euclidean vector error ≤ 3 Lab units per stop across −2…+2. Report gray lightness, hue and chroma trajectories through the full bracket.                                                                                                                                         |
| Grain              | On detrended native flats use window-corrected 2D spectra, radial octaves and channel covariance. Require RMS density variation within 15%, power within 2 dB per resolvable octave and correlation within 0.10. Restrict to bands above scanner noise and below optical cutoff. Report edge anisotropy separately.                                                           |
| Spread             | Subtract local background and normalize by incident source signal. Compare integrated excess and half-energy radius in µm per channel within 20% where detected. Below detection require simulated energy below the measured upper confidence bound. Uniform fields must stay uniform in expectation.                                                                         |
| Preview            | Compare a settled preview with a footprint-matched reduction of export. Low-pass both at the same scale for colour, p95 ΔE00 ≤ 1. Check resolved grain bands separately. Require identical global site decisions for overlapping detail tiles.                                                                                                                                |
| Parity             | Fixed-seed analytic cases and production tiles through Rust, WGSL, Apple, Web, Windows and API. Require identical integer hashes and activation decisions using shared quantized thresholds. Bound normalized stage error at 1e−4 for fixed inputs and use existing stricter gates where applicable. Include odd dimensions, tile seams, rotated crops and 0/50/100 strength. |
| Performance        | Warm 100 MP reference scenes, at least 200 EV and strength ticks per backend after warm-up. Measure input to displayed pixels, target 16 ms p95 and 50 ms hard ceiling. Record p50/p95/max, device, viewport and thermal state. Test cancellations and long export memory bounds.                                                                                             |

Use a shared probability lookup and explicitly specified rounding for activation. Test either side of all quantization boundaries. If float differences flip site decisions, move the decision input to a canonical fixed-point representation before comparing. Compare production pixels at identical seeds. Real film has independent random grains, so its individual specks cannot be pixel-matched.

## 7. Does simulating grains actually help?

Render the same RAW anchors, EVs, output target and profile through these frozen variants. Hold all explicit user Grain settings at zero except the designated control.

| Arm | What changes                                                                                                                           |
| --- | -------------------------------------------------------------------------------------------------------------------------------------- |
| A   | Current Portra 400 LUT at 100%.                                                                                                        |
| B   | New mean development, optical spread and scan. Replace random density by its expectation before transmission.                          |
| C   | Same parameters as B with explicit virtual sites, dye clouds and transmission integration.                                             |
| D   | Same expected **scanned** response as C, estimated by averaging independent transmissions before inversion. No visible random texture. |
| E   | D plus Maple's existing Grain fitted once on training flats to match midgray RMS.                                                      |

- **A vs C** measures total improvement. Require at least 15% lower held-out mean patch ΔE00 and lower exposure-trajectory error, separately on Auto and Neutral. Require the paired 95% confidence interval for improvement to exclude zero. No core scene class may regress by more than 1 mean ΔE00.
- **B vs D** isolates any shift from nonlinear averaging. Check the calibration charts with enough independent realizations for Monte Carlo standard error below 0.1 ΔE00. Report a gain only if it exceeds measurement uncertainty.
- **D vs C vs E** isolates visible texture and tests whether the existing Grain control suffices. Require C to pass the grain gates and improve the equal-weight normalized grain error over E with a paired 95% interval excluding zero. A texture win alone supports a texture claim. If E matches C within uncertainty, choose the cheaper qualified renderer.
- Repeat C with reflected light disabled and with the uniform-field gain preserved. Retain the spatial return term only if it improves held-out halo profiles beyond repeatability without violating colour gates.

Bootstrap paired **scenes**, retaining their entire brackets, with 10,000 fixed-seed resamples. For grain use independent film exposures grouped by setup. Report per-lot results and collect more independent setups if precision is insufficient. Supplement numbers with randomized, blinded reference comparisons at fit and 100% for skin, fine texture and halos. Record observer agreement separately.

## 8. Implementation and qualification sequence

1. **Fixture and baseline.** Add a manifest-driven offline harness alongside [the existing film test](../../../src/scripts/test_film_looks.sh). Validate file hashes, units, registration, scanner controls and split isolation. Render A via maple-cli, commit the scoring protocol and freeze the pilot targets.
2. **CPU oracle.** Implement the equations on patches and small ROIs. Add closed-form tests for neutral normalization, one-stop exposure, half-development, binomial moments, clear-film transmission, and the two-density example. Fit the first stock and validate against development data.
3. **Production rendering.** Implement tiled Rust and WGSL, matched filter footprints, cancellation and the fast preview. Compare each stage against oracle outputs. Wire Film Grain from §1.1 through the hosts and sidecars. Expose the catalog ID only when all supported render paths can resolve it.
4. **End-to-end qualification.** Run blind arms A–E, compatibility, parity and latency tests. Run existing film goldens, ACR colour harness, synthetic gray, adjustment and DCP gates, codegen drift and real sidecar round-trips. Keep legacy budgets intact. Report missing fixtures as unqualified for stock fidelity even if general CI skip-passes.
5. **Release evidence.** Archive a per-scene CSV, aggregate JSON, versioned coefficients, wedge plots, exposure trajectories, density spectra, halo profiles and device timings. Publish a single decision identifying which of colour, grain and spread improved, and which scanner/format the evidence covers. Block release on missing real-film evidence, failed parity, compatibility or performance.

The first experiment can run entirely on chart patches, flats and point-light crops. It should establish whether explicit site simulation earns its cost before spending the live renderer's frame budget.
