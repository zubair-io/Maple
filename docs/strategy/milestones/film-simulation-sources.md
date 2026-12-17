# Film simulation sources

The ten featured looks are the simulation targets. Their existing catalog IDs continue to identify baked LUTs. Simulations use separate versioned IDs. The Rust tables contain approximate manual readings. A versioned simulation ID and its baked LUT counterpart are distinct sidecar values.

| Stock | Format and process target | Manufacturer data to extract |
| --- | --- | --- |
| Kodak Portra 400 | 135, EI 400, normal C-41 | Daylight Status M curves, record sensitivities, dye densities and print grain guidance. [E‑4050](https://kodakprofessional.com/sites/default/files/2025-07/e4050.pdf) |
| Kodak Ektar 100 | 135, EI 100, normal C-41 | RGB characteristic curves, spectral sensitivity, dye densities and print grain information. [E‑4046](https://kodakprofessional.com/sites/default/files/2025-07/e4046.pdf) |
| Kodak Portra 800 | 135, EI 800, normal C-41 | Characteristic, spectral sensitivity and dye-density curves. Use the Portra 800 sheet for this generation. [E‑4040](https://www.kodakprofessional.com/sites/default/files/2025-07/e4040.pdf) |
| Kodak Portra 160 | 135, EI 160, normal C-41 | Status M characteristic curves, spectral data and print grain info for current Portra 160. [E‑4051](https://kodakprofessional.com/sites/default/files/2025-07/e4051.pdf) |
| Kodak Tri‑X 400 | 135, 400TX, D-76 at published conditions | 400TX characteristic curves by developer, spectral sensitivity, diffuse RMS granularity and resolving power. [F‑4017](https://www.kodakprofessional.com/sites/default/files/wysiwyg/film/f4017_trix_320400.pdf) |
| Ilford HP5 Plus | 135, EI 400, ILFOTEC HC 1+31 at 20 °C | Characteristic curve, spectral sensitivity and developer/time guidance. Fit grain separately. [HP5 Plus technical sheet](https://www.ilfordphoto.com/amfile/file/download/file/1903/product/695/) |
| Kodak T‑Max 100 | 135, 100TMX, D-76 at published conditions | Characteristic, spectral and modulation-transfer curves, plus granularity. [F‑4016](https://www.kodakprofessional.com/sites/default/files/wysiwyg/pro/resources/f4016_TMax_100.pdf) |
| Fujifilm Provia 100F | 135, RDP III, normal E-6 | Reversal characteristic, sensitivity, dye density and granularity data. [Provia 100F technical sheet](https://asset.fujifilm.com/www/us/files/2025-06/76ccbf624f1b5db023c093c94917708f/films_provia-100f_datasheet_01.pdf) |
| Fujifilm Velvia 50 | 135, RVP 50, normal E-6 | Characteristic curves, dye densities and granularity. Use AF3‑0221 for RVP50. [Velvia 50 data sheet](https://asset.fujifilm.com/www/tw/files/2026-02/255fa811e5092bf80d09edaeefa257b8/films_velvia-50_datasheet_01.pdf) |
| Kodak Vision 2383 | Print from a defined colour negative, normal ECP‑2D | Printer exposure versus print density, spectral sensitivity, dye densities and LAD calibration. [H‑1‑2383](https://www.kodak.com/content/products-brochures/motion-picture/KODAK-VISION-Color-Print-Film-2383-3383-technical-information.pdf) |

## Chart readings and assumptions

The samples in `raw-core/src/portra400/stocks.rs` are approximate optical densities read from the linked graphs. The horizontal step is 0.5 log₁₀ exposure units, except on the steep print curve. Treat the readout as uncertain by roughly 0.05–0.10 density units in smooth regions and more at steep knees. The number of decimals in the tables does not imply laboratory precision. The exposure origins and grey placements below are approximate.

| Record | Selected chart | First sample | Grey sample index (zero-based) |
| --- | --- | --- | --- |
| Ektar 100 | E-4046 p. 4, daylight | −3 | 3.9 |
| Portra 800 | E-4040 p. 4, EI 800, top left | −3.5 | 3.6 |
| Portra 160 | E-4051 p. 4, daylight | −3 | 4 |
| Tri-X | F-4017 p. 9, 35 mm D-76 large tank, 8 minutes, 20 °C | −3.5 | 3.3 |
| HP5 Plus | November 2018 p. 5, ILFOTEC HC 1+31, 6½ minutes, 20 °C | 0 relative | 4.2 |
| T-Max | F-4016 p. 8, D-76 small tank, 7½ minutes, 20 °C | −3 | 3.9 |
| Provia | RDP III p. 6, E-6 | −3.5 | 4.45 |
| Velvia | RVP50 p. 8, E-6 | −3 | 4.05 |
| 2383 | H-1-2383 p. 4, ECP-2D | −0.5 in steps of 0.25 | per-channel LAD |

Portra 400 retains the E-4050 daylight spectral approximation, scanner inversion and 512-site variance model described in [the study](portra-400.md). The other nine profiles use a faster effective response. For an input record L, sample the chart at the grey index plus log₁₀(L / 0.18) divided by the horizontal step. Use the difference from grey density, multiplied by log₂(10) and the fitted scale, as output stops. Scales are positive for the inverted negatives and negative for the directly viewed transparencies and print. The colour records share 85% of the neutral wedge response to limit colour casts. Saturation is adjusted in stop space. Silver profiles evaluate a single weighted daylight record and use one shared noise sample.

For 2383, invert the three Status A curves at [Kodak H-387](https://www.kodak.com/content/pdfs/motion/Users-Guide-and-Digital-Recorder-Calibration-and-Aims-H-387.pdf) print targets of 1.09, 1.06 and 1.03. Subtract the change in Portra 400 negative density from the resulting log printer exposures. Read the print curves and convert relative density to transmission. The choice of Portra 400 as the input negative is a Maple assumption.

Rust builds 65 quarter-stop samples per profile from −8 to +8 EV. Both renderers interpolate the same samples. The grain envelope follows √(4p(1−p)), with p the normalized green or silver density. Effective grain spread, amplitude, scanner contrast, colour mixing and panchromatic weights are estimates. No matched scan set has been used to measure these parameters. Absolute grain metrics from unlike measurement apertures are not interchangeable.

## Reproduction

Select a simulation on RAW in Film. All original LUT IDs remain available under Legacy Looks. The simulation IDs are defined in `stocks::IDS` and generated into the three host catalogs. Film Strength mixes the simulated and ordinary view in linear display space. Film Grain ranges from 0 to 2.92, defaults to 1.46 and leaves the smooth response intact at zero.

Run `cargo run --release -p raw-core --example film-sweep -- INPUT OUTPUT_DIRECTORY` from the Rust workspace. The example develops one Neutral scene, sweeps −3 to +4 EV for each stock, checks finite output and nondecreasing mean brightness, and reports stock ID, EV, smooth mean and RMS change in encoded 8-bit luma. It saves default-grain previews at 0 EV. Use a new output directory. A 16-bit linear sRGB source can be supplied via `--linear-srgb-tiff` when a separate decoder is required.

These checks characterize Maple's implementation. Film fidelity still requires paired captures, documented development and a fixed scanner or viewing reference.

## Initial validation

These measurements describe the initial development build at base `cf6d05cec1`. The port to current Maple uses the shared Apple Film panel and the newer GPU preview path. Windows UI work is deferred. The .NET experiments below used a local test harness and do not establish Windows application support.

The 90-source Portra study set produced 7,200 pairs at a 512 px long edge, each at grain zero and the default. Two sources used the study's linear TIFF inputs. Every exposure sequence passed the finite and monotonicity checks. The synthetic 100 MP field at +4 EV hit the Velvia highlight plateau and had zero measured grain after quantization. These tests use Neutral and disable automatic exposure.

On the 96 × 64 batch-transfer DNG, all ten Swift sidecars produced identical 8-bit RGB between the Apple native renderer and the CLI. In Chromium, the largest absolute difference was one code between WASM CPU and Apple, and two codes between WebGPU and WASM CPU. The direct Rust versus Metal float view and live-chain tests passed the 0.0001 per-channel limit. A separate Metal view comparison at a 128 px long edge covered all 90 study inputs, ten stocks, eight exposures and grain at 0 and 1.46. All 14,400 results stayed below 0.0001. The maximum absolute channel difference was 0.00006176 rounded up, on source 030 at +4 EV with Portra 400 and default grain.

The release Metal timing test on an Apple M5 Max used the 12288 × 8192 reference DNG, a warmed live session and 21 grain adjustments per stock. At 3840 × 2560 the medians ranged from 6.39 to 9.94 ms. The largest 95th percentile was 11.97 ms. The frame pool reported no further allocations after warmup. This excludes decoding, presentation and UI scheduling. A separate synthetic debug run at 3840 × 2160 had 95th percentiles above 16 ms for Portra 400 and Portra 160. The corresponding release run stayed at or below 8.99 ms at the 95th percentile across ten stocks at 3840 × 2160. Run `cargo test --release -p raw-gpu --lib film_reference_tick -- --ignored --nocapture` for the reference test.

The same warmed release measurement ran on each of the 90 study inputs with the preview long edge capped at 1,732 and 3,840 px. At the smaller size, the slowest median was 4.654 ms and the largest p95 was 11.241 ms. At the larger size, the slowest median was 9.213 ms. Of 900 scene and stock combinations, 899 had p95 under 16 ms. Portra 160 on source 024 reached 16.022 ms. Five repeat runs of that case measured p95 between 5.462 and 6.714 ms. The first result is retained. No warmed run allocated extra frame-pool buffers.

The no-film baseline check covered 20 RAWs under both Auto and Neutral. Six cases lacked matching ACR settings metadata, so Photoshop regenerated their references in an isolated directory and the settings audit passed. All 20 Auto and 19 Neutral comparisons passed. Neutral on `test_0011.ARW` exceeded the 0.0113 channel bias limit with RGB bias of +0.0378, +0.0315 and +0.0312. Building the CLI from the unmodified revision `cf6d05cec1` and rerunning the same Neutral batch case produced a byte-identical PNG. The existing failure remains open. No budgets or committed references changed.

The .NET bridge check runs all ten selections through the native curves preview at 64% strength. It checks for distinct output, visible grain and an exact return to the baseline at zero strength. The local run used the macOS Rust dynamic library with the Windows C# bindings.

A second check, `FilmSimulationNativeTests`, uses the 96 × 64 DNG and the as-shot white balance supplied by the decoder. On this fixture the initial 6500 K slider value differs from the camera white balance. Using that value for a live preview while omitting temperature from the exported sidecar produced up to 17 codes of disagreement. The test follows the editor’s normal initialization, which transfers the camera values to the sliders after decode. It saves each stock at 0, 1.46 and 2.92 through the real sidecar store, compares each live preview to a full native file render, and queues 30 PNGs with an absent LUT directory.

For those 30 matched sidecars, the maximum absolute channel difference from the CLI in 8-bit sRGB was zero for the Windows PNG export, the Swift renderer and the Swift sidecar round trip. The C# live CPU preview, Chromium WASM CPU and WebGPU each differed by at most one code. These comparisons cover the host bindings on macOS. The Windows lifecycle test exercises the actual WinUI panel, including grain range, selection and undo to a legacy look. Its execution still requires Windows.

The macOS release build and three Film panel UI tests passed. The iPhone 17 Pro and 13-inch iPad Pro simulators on iOS 27.0 both selected Portra 400 on the packaged DNG, exposed Film Grain at 1.46 and hid it again when cleared. The UI tests check controls. A separate Swift editor test used a writable DNG copy to save, flush and reopen all ten simulations at 2.92, 0, 1.8 and 1.46 with strength 73. The original bytes were unchanged. This covers repeated edits where the passthrough writer previously duplicated film attributes.
