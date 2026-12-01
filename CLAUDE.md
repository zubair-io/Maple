# Maple

A professional, non-destructive RAW photo editor by Just Maple. Runs natively on macOS, iPadOS, and iOS via a Swift + SwiftUI shell, and in evergreen browsers via Angular — both backed by a shared Rust image-processing core.

The product bar is: color quality that a working photographer will trust, and a slider that responds inside a single 60Hz frame on a 100MP RAW.

## Product summary

Three-column shell (sources tree / image grid / detail inspector) on desktop and tablet, single-column on phone. Two modes — **Browse** (grid) and **Full image** (large preview with filmstrip). Every edit is non-destructive and persists to **XMP sidecars** — originals are never touched.

The product surface is documented in `docs/features.md`. The UI contract is the Maple UI design system: `docs/unified-component-catalog.md` plus the per-component contracts under `docs/design/maple-ui/components/`. These are the source of truth, not this file. The full doc index is `docs/README.md`. For the engineering contract (file-size budget, commit rules, tooling), see `CONTRIBUTING.md`.

## Load-bearing principles

Treat these as invariants. If you're about to violate one, stop and ask.

1. **Non-destructive only.** Original files are never modified. All edits go to `.xmp` sidecars. The sidecar is the contract; the pixels are derived.
2. **Scene-referred pipeline.** The working space is linear Rec.2020 D65 at f32. Exposure is a linear multiply. A single view transform at the end of the chain compresses scene range into display range. Nothing before the view transform clips.
3. **One Rust core, one GPU chain, four bindings.** Color math (decode, demosaic, calibration, LUT generation, dehaze, deconvolution) lives in `src/raw-pipeline/raw-core`; the GPU develop chain is a single wgpu/WGSL implementation in `src/raw-pipeline/raw-gpu` gated against the CPU reference. The core reaches Apple as a C-FFI static library (xcframework), browsers as WebAssembly, the API as a `bun:ffi` dylib, and Windows as a directly linked DLL. See `docs/architecture.md`.
4. **Parity before features.** Pixel parity between Apple and Web is a merge gate, not an aspiration. See `docs/testing.md` for the harness.
5. **Performance is a product feature.** Target: slider tick renders a new preview inside 16ms on supported hardware. No feature ships that breaks that budget on the reference scene set.
6. **Finish the work — no placeholder shortcuts.** Ship complete, working implementations. Never leave stubs, `TODO`/`FIXME` gaps, hard-coded fake data, empty handlers, or "wire this up later" holes dressed up to look done. If something genuinely can't be completed in one pass, **stop and say what's blocking** — don't paper over it. The only allowed exception is deliberate, incremental staging that is tracked by a referenced ticket and called out explicitly in the code (e.g. an overlay gated behind `#629` with a comment saying so); a silent placeholder is never acceptable. When in doubt, do the real thing.

   The same bar applies at the epic level, not only within a single file or PR. A piece of work that a plan, a design doc, or a sequencing decision split into an ordered set of sub-issues is not "done" until every sub-issue in that set has landed — completion of the first slice is a progress checkpoint, not a finish line, and is not itself a reason to pause. A genuine blocker looks like a decision only the human requester can make, a missing credential or fixture, or a merge outside current authorization; a separate ticket number for the next slice is not, on its own, one of those. Sub-issues with no dependency on each other's output — independent Settings pages, independent Worker projects, and the like — are natural candidates for parallel implementation rather than an artificially imposed sequence.

7. **YAGNI — build for today's requirement, not a speculative tomorrow.** "You Aren't Gonna Need It," the Extreme Programming / agile principle: implement only what a current ticket actually requires. Don't add config knobs, abstraction layers, generic "frameworks," extra parameters, or extension points on the bet that they'll be useful later — speculative generality is a cost now (more code to read, test, keep at parity across three pipelines) against a benefit that usually never arrives. Prefer the concrete implementation that solves the case in front of you; generalize when a _second_ real caller forces it, not before. This bounds _what_ you build; #6 governs how completely you build it — the two are complementary, not in tension: scope tightly, then finish what's in scope with no stubs. If a requirement seems to call for speculative scaffolding, **stop and ask** rather than building it on spec.

8. **Auto is the default profile, by design — this is settled.** AgX is chosen for its highlight roll-off and clipping headroom, which is why `Profile::Neutral` looks flat: that is AgX working as intended, not a defect. `Profile::Auto` takes that neutral render and fits colour and contrast back toward the camera's **embedded JPEG preview**, which is the closest reference available for "the colours the photographer expects." The product is both halves together — AgX's extended range _and_ colour close to ACR or the in-camera rendering. Shipping Neutral as the default would keep the range and throw the colour away, so Neutral-as-default is not an open question. Measured for #2441: Auto vs Neutral is grand mean ΔE2000 5.98 over 20 fixtures (7.48 over the 16 where Auto engages), and because the server's `thumb`/`preview` stages extract that same embedded JPEG for unedited RAWs, flipping the default would make every unedited asset's full view disagree with its own grid thumbnail — a divergence no cache-version bump repairs, since those stages carry their own `targetVersion`. Neutral stays a first-class _selectable_ mode. Work in this area goes into making Auto better: robustness when no embedded JPEG can be extracted (Auto silently equals Neutral there today), damping when the preview is unreliable, and exposing the picker on Web and Windows, which have none.

## Tech stack

| Layer         | Apple                                 | Web                                | Shared                         |
| ------------- | ------------------------------------- | ---------------------------------- | ------------------------------ |
| UI            | SwiftUI                               | Angular 21 + standalone components | —                              |
| State         | `@Observable` (Observation framework) | Signals + RxJS observables         | —                              |
| Image decode  | Rust core via C-FFI (xcframework)     | Rust core via WASM                 | `raw-core` crate               |
| GPU pipeline  | wgpu → Metal                          | wgpu → WebGPU (WASM-CPU fallback)  | One WGSL chain in `raw-gpu`    |
| Sidecar I/O   | Custom XMP writer in Swift            | Custom XMP writer in TypeScript    | Schema validated on both sides |
| Thumbnails    | `CGImageSource` + disk cache          | WASM thumb extraction + IndexedDB  | —                              |
| API (web)     | —                                     | Angular `HttpClient` → Bun/Elysia  | Shared DTO types via codegen   |
| Offline (web) | —                                     | Angular service worker + IndexedDB | —                              |

## Project layout

```
src/
  apple/                      # Xcode project: Maple (macOS/iOS/iPadOS), local-only
    Maple.xcodeproj           # Shared scheme "Maple"
    Maple/                    # App target (app entry, app shell, navigation, settings, deep links)
    MapleTests/ MapleUITests/ # App-target tests; XCUITest visual harnesses
    Packages/MapleCore/       # One package, one module per layer (docs/apple.md § MapleCore):
                              #   MapleEditModel, MapleFormats, MapleRender, MapleSources,
                              #   MapleSourceSMB/Photos/Immich, MapleLibrary, MapleCore umbrella
    Packages/MapleUI/         # Design-system components (Mui* views), one module per tier
                              #   (MapleUIAtoms … MapleUIPages) behind the MapleUI umbrella
    Packages/MapleEditorUI/   # The app's view modules: MapleTheme, MapleCanvasUI, MapleEditorUI, MapleLibraryUI
    Packages/MapleMCP/        # Local MCP agent bridge
    Frameworks/               # RawPipeline.xcframework (module maps committed; headers & libs generated by build-xcframework.sh)
    scripts/                  # build-xcframework.sh
    ci_scripts/               # Xcode Cloud bootstrap
  raw-pipeline/               # Rust core (cargo workspace)
    raw-core/                 # Pure Rust image math (no platform deps)
    raw-gpu/                  # wgpu/WGSL GPU develop chain (Metal, WebGPU, lavapipe in CI)
    raw-ffi/                  # C-FFI static lib + cbindgen headers (Apple, Windows, bun:ffi)
    raw-wasm/                 # wasm-bindgen bindings for Web
    maple-cli/                # Deterministic headless CLI harness
    maple-pano/               # Panorama stitching
    codegen/                  # Rust → Swift/TS/SCSS/WGSL generator (run via tools/codegen.sh)
  web/                        # Angular workspace
    projects/maple/           # Self Hosted library app, served by the API
    projects/maple-syrup/     # Maple Hosted: browser-only app (Azure Blob deploy) + Maple UI gallery
    projects/maple-common/    # Shared library (components, stores, render worker, XMP)
    e2e/                      # Playwright
  api/                        # Bun + Elysia + SQLite (Self Hosted backend, indexer, workers)
    src/                      # routes, auth, db, workers, indexer, enrichment, fs, ffi, ...
    native/                   # libmaple_core dylib consumed via bun:ffi
  windows/                    # Rust host crate + WinUI 3 (C#) shell
  cloudflare/                 # Thumbnail-cache Worker (R2 edge cache)
  scripts/                    # Colour/pano/search harnesses, compare_images.py, dev-self-hosted.sh
tools/                        # File-budget gates, codegen.sh, maple-ui contract check, calibration
test-fixtures/                # RAWs gitignored; ACR references, budgets.json, corpora committed

docs/                         # See docs/README.md for the index
  architecture.md features.md pipeline.md apple.md web.md api.md server-api.md
  indexer-enrichment.md windows.md xmp-canonical-format.md caching.md zoom.md pano.md
  testing.md best-practices.md unified-component-catalog.md design/maple-ui/components/
```

## Read before editing

- **Changing a color pipeline stage?** Read `docs/pipeline.md` and `docs/testing.md`. Every stage change runs the parity harness, and a raw-core stage change needs the matching WGSL change in `raw-gpu` (see `docs/pipeline.md` § GPU path).
- **Adding an Angular component?** Read `docs/best-practices.md` § "Angular". TL;DR: standalone, signals, `input()`/`output()`, separate `.ts`/`.html`/`.scss` files, observables at the service layer, view models in components.
- **Adding a Swift view?** Read `docs/best-practices.md` § "Swift". TL;DR: `@Observable`, actor-isolated I/O, generation-counter guards for async state.
- **Touching the XMP schema?** Read `docs/xmp-canonical-format.md`. Schema changes are versioned; passthrough XML preserves unknown fields byte-for-byte.
- **Writing Rust?** The house style is `.claude/skills/rust-style/SKILL.md` (the `rust-style` skill): the Google Rust Style Guide adapted to Maple, with the repo's stricter invariants (no panics on bad input, determinism, no render-loop allocation) listed first.
- **Touching the describe stage?** Read `docs/indexer-enrichment.md` § describe first — it covers the structured `VisionDoc`, the preview-stage dependency, and the no-XMP-for-derived-data invariant. qwen2.5-vl is the sole OCR source.

## Build & test — Apple

The app is an Xcode project (`src/apple/Maple.xcodeproj`) that consumes a local Swift package at `src/apple/Packages/MapleCore/` plus the `Frameworks/RawPipeline.xcframework` binary built from the Rust core.

**First build after clone:** the `libraw_ffi.a` static libraries (200–500 MB each, over GitHub's limit) and the generated `RawPipeline.h` headers inside the xcframework are gitignored. Build them once before the first Xcode build or package test:

```bash
./src/apple/scripts/build-xcframework.sh
```

The script defaults to a **release** build. Pass `--debug` only for fast-compile iteration when pano performance is irrelevant — a debug xcframework makes `maple_pano_stitch` run ~16× slower (measured: 5785s debug vs 353s release for the same 21-frame stitch on M4). CI (Xcode Cloud) always builds release.

This needs Rust + cbindgen + `nasm` (`brew install nasm`; the x86_64 slice's AV1 encoder assembly) + the iOS/macOS Rust targets (`rustup target add aarch64-apple-ios aarch64-apple-ios-sim aarch64-apple-darwin x86_64-apple-darwin`). The script regenerates the Headers, the `module.modulemap`, and the per-platform static libs.

```bash
# macOS build
cd src/apple
xcodebuild -project Maple.xcodeproj -scheme "Maple" -destination 'platform=macOS' build

# iOS simulator (pick any installed arm64 simulator; iPhone 17 Pro / iPhone 16 Pro work)
xcodebuild -project Maple.xcodeproj -scheme "Maple" \
           -destination 'platform=iOS Simulator,name=iPhone 17 Pro' build

# Unit tests (runs inside the local package — Xcode test target is a stub)
cd Packages/MapleCore && swift test
```

The xcframework's iOS simulator slice is arm64 only today, so `-destination 'generic/platform=iOS Simulator'` fails on the x86_64 link step — pass a specific simulator destination instead.

When testing a UI change:

1. Build via `xcodebuild` or open `Maple.xcodeproj` in Xcode.
2. Launch the built `.app` (macOS) or install on the simulator (iOS).
3. Use accessibility tree inspection, not coordinate taps — every interactive element must have an accessibility label.
4. Screenshot before and after; `capture_logs` catches runtime errors.

If ΔE numbers don't move after a `raw-core` edit, the xcframework is stale. Rebuild it.

### UITest visual harness

Companion to the Rust color-pipeline harness at `src/scripts/test_color_pipeline.sh`. Same metric (CIEDE2000), different scope: live SwiftUI canvas screenshot vs committed golden, instead of `maple-cli` PNG vs the embedded camera JPEG. Lives in the `MapleUITests` Xcode target at `src/apple/MapleUITests/`.

Run locally:

```bash
xcodebuild test \
  -project src/apple/Maple.xcodeproj \
  -scheme "Maple" \
  -destination 'platform=macOS' \
  -only-testing:MapleUITests
```

No trailing `NAME=value` override needed (or wanted — see the #2366 note below): the scheme's own `TEST_RUNNER_MAPLE_UITEST_FIXTURE_ROOT`/`TEST_RUNNER_MAPLE_UITEST_GOLDENS_ROOT` already default to the repo's `test-fixtures/raws/` and `src/apple/MapleUITests/Goldens/`.

The harness launches Maple with `MAPLE_UITEST_FIXTURE=test_0017.dng` (resolved against `MAPLE_UITEST_FIXTURE_ROOT`), waits for the refine pass to publish a preview (`canvas-render-ready` accessibility identifier flips on), screenshots the canvas, and diffs against the committed PNG at `src/apple/MapleUITests/Goldens/test_0017-default.png`. Goldens are tiny (canvas-only crop — no chrome) and commit to the repo.

**#2366 — env vars need the `TEST_RUNNER_` prefix, not a plain `NAME=value` xcodebuild arg.** `UITestFixtureRoot.current()` (used by `MapleAppDriver`)/`GoldenStore.goldensRoot()` run inside the XCUITest _runner_ process (`MapleUITests-Runner.app`, distinct from the app under test), which only ever sees scheme-declared environment variables carrying the `TEST_RUNNER_` prefix (Xcode strips it before injecting them) — a plain `MAPLE_UITEST_FIXTURE_ROOT=...` trailing arg to `xcodebuild test` sets a _build setting_, not a process environment variable, so it never reaches either process. The scheme's `TestAction` (`shouldUseLaunchSchemeArgsEnv = "NO"`, its own `<EnvironmentVariables>` block) is the place Xcode actually consults for a test run, and the `TEST_RUNNER_` prefix is what carries a value across into the runner process at all — moving these back into `LaunchAction`, or dropping the prefix, silently reproduces the original bug. On the iOS Simulator the scheme's `$(PROJECT_DIR)` arrives in the runner unexpanded, so `MapleUITests/Helpers/UITestFixtureRoot.swift` treats it as unset and falls back to the repo root baked in at compile time (`#filePath`) — which is why the iPhone gates execute under plain `xcodebuild test`; a fixture missing there skip-passes, while one missing at an explicitly named `TEST_RUNNER_MAPLE_UITEST_FIXTURE_ROOT` fails. Located fixtures are then copied into a fresh tmp directory before the app launches — `Maple.entitlements`' sandbox has no grant for arbitrary repo paths, so pointing the app straight at `test-fixtures/raws/` loads an asset title with a permanently blank canvas (the read is silently denied); staging under `NSTemporaryDirectory()` is the same mechanism `StagedFixture` already relies on.

Re-record by deleting the PNG and re-running — the harness will write a new baseline and fail with a "baseline written" message. Open the file, eyeball it, then commit + re-run.

Without fixtures (CI without `test-fixtures/raws/test_0017.dng`), the test calls `XCTSkip` — soft pass, mirrors the `test_color_pipeline.sh` "no fixtures, skipping" pattern.

**First-time-on-a-machine caveat (macOS):** the UI test runner asks for keychain / TouchID auth on its first launch. The `xcodebuild test` invocation will hang for several minutes and then fail with `LocalAuthentication ... System authentication is running. ... BiometryType=1`. The fix is to authorize once interactively — opening the project in Xcode and running the test through the IDE the first time produces an OS prompt the user can accept; subsequent CLI runs reuse the cached credential. There is no headless workaround on stock macOS.

**#2525 — the automation-mode handshake failure is resolved by the toolchain upgrade.** The Sept 2026 "Timed out while enabling automation mode" on every class (macOS 26.6.2 + Xcode 26.4) does not reproduce on macOS 27.0 + Xcode 27.1: `LaunchScreenshotUITests` passes 3/3 and `PoisonedCacheUpgradeUITests` executes (its assertion failure there is #4255, a first-execution calibration issue, not the handshake). Note `automationmodetool` still reports "disabled, requires user authentication" on the working machine — that report does not gate execution, so don't chase it.

The Swift CIEDE2000 port at `src/apple/MapleUITests/Helpers/CIEDE2000.swift` is cross-validated against `src/scripts/compare_images.py` by `CIEDE2000Tests`, against the calibration PNG pair at `src/apple/MapleUITests/Goldens/.calibration/`. Regenerate the expected JSON via:

```bash
python3 src/scripts/compare_images.py \
  src/apple/MapleUITests/Goldens/.calibration/a.png \
  src/apple/MapleUITests/Goldens/.calibration/b.png \
  > src/apple/MapleUITests/Goldens/.calibration/expected.json
```

### Slider-matrix harness (retired)

`SliderMatrixUITests` compared per-slider canvas screenshots against ACR-rendered references. ACR comparisons were retired from CI and colour gates by owner direction (#5000); the test source is archived at `test-fixtures/qualification/experiments/retired-acr/SliderMatrixUITests.swift.txt` and is no longer part of the `MapleUITests` target. Do not reinstate it or ACR targets. Colour accuracy is gated by `src/scripts/test_color_pipeline.sh` (Auto vs the embedded camera JPEG).

## Build & test — Web

```bash
# Dev server
cd src/web
bun run start:maple           # `maple` (Self Hosted UI) on http://localhost:4201
bun run start:syrup           # `maple-syrup` (browser-only) on http://localhost:4200

# Build/rebuild WASM — required once in every fresh clone or worktree before
# `ng serve` / `ng build` / `ng test` will resolve `./pkg/raw_wasm`; the pkg/
# is gitignored (src/web/README.md § "Angular dev server"). `start` and
# `build` re-run this automatically via prestart/prebuild npm hooks, but
# `test` has no pretest hook, so run it by hand first if you're only running
# the suite. Bare `wasm-pack build --target web` is NOT equivalent — this
# crate needs nightly + `-Z build-std` to link its atomics/bulk-memory target
# features (raw-wasm/.cargo/config.toml), which the wrapper below supplies:
cd src/raw-pipeline/raw-wasm
bash build.sh          # --target web --release --features gpu,parallel -Z build-std
cd ../../web
bash scripts/sync-raw-wasm.sh   # copies pkg/ into maple-common

# Format + test (there is no web lint step — Prettier is the only style gate)
cd src/web
bun run format        # prettier --write over files this branch changes vs origin/main
bun run format:check  # mirrors CI's format gate (.github/workflows/cross.yml format-check)
bun x ng test maple-common   # `bun run test` is bare `ng test` with no default project — pass one
bun x ng test maple
```

To load a RAW file in dev automation without the native picker, drop it into `projects/maple/public/test.dng` and feed it into the hidden `<input type="file">` via `DataTransfer`. Setting `input.files` programmatically does not fire `change` — the synthetic event is required.

**Canvas color-space (Web):** on WebGPU-capable browsers the live canvas routes through `render_bytes_gpu` (the GPU live path); `render_bytes` (WASM-CPU) is the fallback when WebGPU is unavailable. The Rust `WebLiveSession::open` (`src/raw-pipeline/raw-wasm/src/web_live_session.rs`) configures the canvas surface as **display-P3** once at session open; the render worker (`src/web/projects/maple-common/src/lib/raw-pipeline/raw-pipeline.worker.ts`) only reports the achieved tag. This matches the wide-gamut output of the core; do not assume an sRGB canvas. See `docs/web.md`.

## Build & test — API (Bun / Self Hosted)

```bash
cd src/api
bun install
bun test                      # unit + integration tests
bun run dev                   # Elysia on http://localhost:3000

# Native core as a bun:ffi dylib (rebuild after raw-core / raw-ffi changes)
./src/api/scripts/build-raw-ffi.sh
```

The API serves the pre-built `src/web` Angular bundle for a complete Self Hosted deploy. Pipeline stages, the discover sweep, user jobs, folder imports and scheduled maintenance (including the auth expiry sweep and the nightly SQLite backup, which no longer run in the API process) run on a Temporal server, `127.0.0.1:7233` unless Settings → Workers says otherwise; `temporal server start-dev` is enough for development, and `bun test` starts its own. `docs/temporal.md` covers the lanes, outages and the one-namespace-per-server rule. There is no database service to start: the whole library index is one SQLite file at `./data/maple.sqlite` (override via `MAPLE_SQLITE_PATH`), which the server creates and migrates on its first boot.

## Build & test — Rust core

```bash
cd src/raw-pipeline
cargo test -p raw-core --lib            # ~840 lib tests (70 ignored, fixture-gated)
cargo test -p raw-core --all-features   # includes fixture-gated tests

# Color accuracy gate (CI gate — Auto vs each RAW's embedded camera JPEG)
src/scripts/test_color_pipeline.sh
FILTER=baseline src/scripts/test_color_pipeline.sh   # subset to baseline cases for a fast spot-check

# CLI harness — deterministic, headless, matches WASM/Swift-FFI output
cd src/raw-pipeline
cargo run --release --bin maple-cli -- batch manifest.json --out-dir candidates/
```

Diagnostic examples:

```bash
# Per-stage RGB dump at one pixel through the full pipeline
cargo run --release -p raw-core --example stage-trace -- <DNG> <X> <Y>

# Raw-value statistics vs declared white_level
cargo run --release -p raw-core --example raw-stats -- <DNG>
```

Fixtures at `test-fixtures/raws/` (repo-root, not under `src/raw-pipeline/`) are gitignored. Reference RAW is a 100MP Hasselblad L3D-100c (DJI Mavic 4 Pro) frame at `test-fixtures/raws/dji-mavic3pro-100mp.dng`.

### Shared Rust builds (sccache) — required on any machine with several worktrees

Every worktree builds its own `src/raw-pipeline/target` (20–27 GB each, release builds take 5–25 minutes), and a few parallel sessions will fill a disk and starve each other of CPU. Compile through `sccache` so identical crate compilations are shared across all worktrees and branches:

```bash
brew install sccache
mkdir -p ~/.cargo && touch ~/.cargo/config.toml
cargo config get build.rustc-wrapper   # see what is already set before changing anything
```

Then **merge** these keys into `~/.cargo/config.toml`; if it already has a `[build]` or `[env]` table, add the keys to that table instead of appending a duplicate table (a duplicate table makes cargo reject the file):

```toml
[build]
rustc-wrapper = "sccache"
incremental = false        # sccache cannot cache incremental builds

[env]
SCCACHE_CACHE_SIZE = "60G"
```

Verify with `cargo config get build.rustc-wrapper` and `sccache -s` (hits appear after a second build in another worktree).

- The cache lives outside the worktrees (`~/Library/Caches/Mozilla.sccache`), so deleting a worktree's `target/` is cheap: the next build is mostly cache hits.
- `build-xcframework.sh` hardcodes `CARGO_TARGET_DIR`; sccache still applies because it wraps `rustc`, not the target dir. Do not point worktrees at one shared `CARGO_TARGET_DIR`: concurrent builds then serialize on cargo's lock and thrash each other's fingerprints.
- When a build is finished and you are idle, delete your worktree's `target/`, `.build/` and DerivedData; CI, not a local build, is the merge evidence.

### Parallel agents and shared CI

- **Rebase once, right before merge.** Every push restarts the whole CI suite. While iterating, push a fix once and do not chase `main` with repeated rebases. When the PR is otherwise ready, rebase onto the current `main` once (or earlier if GitHub reports a real conflict, merge state `DIRTY`), so the required checks run against the base the PR will land on. That one rebase is the merge contract; the rule is about not rebasing on every `main` advance in between.
- **Silent reinterpretation needs a converter (#5007).** There is no pipeline output version to bump anymore, and evidence records are gated only on their corpus, so a colour change needs no version bump and no record re-recording. But a change that alters what an already-stored sidecar value _means_ must ship a per-field, load-time converter in the same PR — a version stamp on the affected field plus conversion into the current frame on load, following the `papp:WbScaleVersion` pattern (`docs/xmp-canonical-format.md`) with implementations in raw-core and each platform reader, pinned by tests. No converter, no merge. A semantics-version bump (for example a new `WbScaleVersion`) must also re-record `sidecar_contract_apple` and `sidecar_contract_api` in the same PR — no version gate remains to stale them automatically. Pure pixel-math changes need nothing beyond the colour harness.
- **Heavy local suites one at a time.** Check `uptime` first and wait if the one-minute load is above about 40; never use broad `pkill -f` patterns, stop only the processes you started, by PID.

## Objective color testing — embedded camera JPEG

Auto's appearance target is the camera's embedded JPEG. Neutral retains its
AgX appearance. Adobe Camera Raw image comparisons are retired from CI and
color test gates by explicit owner direction (#5000); they are not merge or
qualification requirements. Do not reinstate ACR targets to diagnose Auto.

```bash
src/scripts/test_color_pipeline.sh            # canonical Auto-to-JPEG gate
FILTER=test_0000 src/scripts/test_color_pipeline.sh
src/scripts/test_synthetic_grey.sh            # neutral/flatness invariants
src/scripts/test_grey_adjustments.sh          # closed-form slider predictors
src/scripts/test_grey_dcp.sh                  # DCP matrix-path correctness
```

The physical Auto gate renders each RAW with Profile=Auto and compares it to
its own extracted, display-oriented, sRGB-normalized embedded JPEG. It measures
signed RGB bias in five reference-luma bands at the unchanged 0.05 limit.
Render errors, empty fixture selections and zero measurable comparisons fail.
Missing embedded previews are reported separately, never as passing matches.
CI without RAWs explicitly reports physical accuracy as NOT TESTED.

`MAPLE_CLI` pins a renderer, `RAW_DIR` selects physical RAWs, and `OUTPUT_DIR`
selects a new evidence directory. `MANIFEST` may select baseline RAW paths;
its Adobe outputs are never read. Preserve per-image PNGs, logs, hashes and
metrics. Do not loosen the JPEG bias budget to conceal failures.

Keep independent closed-form math, sensor/decode, exposure, white balance,
clipping, detail, CPU/GPU parity and performance tests. Internal algorithms
with historical Adobe names remain tested against mathematical or JPEG targets.
Historical ACR results and manual `diagnose_acr_*.sh` tools remain diagnostic
records, not active color tests. The legacy `color_harness` qualification record
is archived evidence, not proof of Auto-to-JPEG accuracy.

## Cross-platform parity

Every constant and schema that appears in more than one language is single-sourced from `raw-core` and emitted by the `codegen` crate (`src/raw-pipeline/codegen`), driven by `tools/codegen.sh`. It writes:

- Swift `let` constants (`AdjustmentModel+Generated.swift`, `UITokens.swift`)
- TypeScript `export const` constants (`adjustment-model.generated.ts`, `ui-tokens.ts`)
- SCSS tokens (`_ui-tokens.scss`)
- WGSL consts for the GPU path (`color_matrices.wgsl`, `agx_coeffs.wgsl`)

The `codegen-drift` CI job (`.github/workflows/cross.yml`) confirms the committed outputs match a fresh generation, so the per-platform copies cannot drift. When a matrix or schema changes, run `tools/codegen.sh` and commit the regenerated files.

## Performance invariants

- **Slider tick:** 16ms target, 50ms hard limit, on the reference scene set.
- **Cold image open (cached):** one frame (~35ms) from click to pixels.
- **Cold image open (uncached):** 250–1000ms. Show progress.
- **Two-phase rendering:** fast phase (viewport, screen-res, cancellable) → 150ms debounced refine phase (full image, full resolution).
- **Caches:** shared on-share derivatives under `.maple/` (`thumbs/<sha16>.avif` at 512 px, `previews/<file>.avif` at 1280 px, freshness-checked against original + sidecar mtimes), the Apple `RenderedPreviewCache` (folds `sidecar_mtime` into the key — the adjustment-version proxy, so any slider change bumps it), the single-entry `RawImageCache` plus the `RenderActor` decoded-image slot (keyed on the stripped adjustment model, not mtime), and on web IndexedDB + in-memory equivalents. Every cache, its key, and its invalidation trigger is tabulated in `docs/caching.md` — read it before adding one.

If a new feature adds allocation inside the render loop, it does not ship. If it adds a round-trip across the WASM boundary per slider tick, it does not ship. Budget first, optimize later only when profiling says so.

## Conventions

- **Don't keep template scaffold code around.** If an Xcode or Angular generator leaves a placeholder (`ContentView`, `AppComponent` hello-world), delete it when you replace it.
- **Prefer functional, immutable style.** Compute a value through immutable bindings (a ternary or a helper call) and early-return guards instead of mutating one binding across successive `if` branches — each binding is named once and the code reads as a pipeline of values. In TypeScript that means `const` over a reassigned `let`; in Swift use `let` (not `var`) and in Rust `let` (not `let mut`) wherever the value doesn't truly need to change. Write it this way the first time, not after review. e.g. `const stripped = name.replace(CIVIC_PREFIX, '').trim(); const final = stripped.length > 0 ? stripped : name; return final === 'New York' ? 'New York City' : final;` — not a `let out` mutated through successive `if`s.
- **Prefer SPM modules** over a monolithic app target as soon as a feature has more than ~3 files. The edit model, sidecar formats, render path, source adapters and library values are separate modules of `src/apple/Packages/MapleCore` (`Sources/<Module>`); dependencies only point downward, as listed in `docs/apple.md` § MapleCore.
- **Prefer Angular library projects** in `projects/maple-common` for cross-cutting code (used by both Hosted and Self Hosted deployments of the same Angular shell).
- **No mocks for the sidecar layer in tests.** Round-trip against real `.xmp` files in a temp directory. XMP is the contract; mocks let bugs through.
- **Bundle ID:** `app.justmaple.aperture` (tests append `.Tests` / `.UITests`).
- **Every PR closes a ticket.** Before starting work, ensure a GitHub issue exists for it — if not, open one (`gh issue create`) and add it to the right Project board (Files for FP work, KTLO for hygiene/bugs/refactors). Every PR description must include a `Closes #N` (or `Fixes #N`) line so the ticket auto-closes on merge. No drive-by PRs without a ticket.
- **Open PRs as ready for review, not draft.** Drafts don't trigger CI or code review; open every PR ready so the gates run and reviewers see it immediately. If a branch genuinely isn't ready, don't push the PR yet.
- **Merge PRs with "Rebase and merge," keep feature branches rebase-clean.** This repo uses GitHub's "Rebase and merge" as the standard merge strategy, not "Create a merge commit" or "Squash and merge" — it keeps `main`'s history linear and matches each landed commit to a real, individually-reviewable change. That means a feature branch must itself stay linear: when `main` has moved ahead, bring it up to date with `git fetch origin main && git rebase origin/main` (resolving any per-commit conflicts as they come up) and `git push --force-with-lease`, not `git merge origin/main`. A branch containing merge commits can't be rebased onto `main` by GitHub's UI ("This branch cannot be rebased due to conflicts") even when the actual content has no conflicts — if that happens, rebase the branch onto `main` locally to linearize it (dropping the merge commits) before pushing again.
- **Required checks must pass before merge; freshness is required for releases.** Read check state fresh at merge time: a red or pending required check blocks merging. Ordinary PRs may auto-merge without rebasing onto every new main commit, provided GitHub reports no conflicts and required checks pass. Rebase for actual conflicts and use fresh CI after changing a PR. Release creation validates a pinned main revision and refuses to tag if main moves; the required release handoff check only allows the exact version-only commit whose parent is current main. Every main push refreshes that gate. See `docs/releases.md` for release freshness and its asynchronous race limits.
- **Configure via the settings system, not new env vars.** App and runtime configuration belongs in Maple's DB-backed settings (the `worker_config` / enrichment-config tables, surfaced through the settings pages — `/settings/workers`, `/settings/enrichment`), not in new environment variables. A DB-backed setting is operator-toggleable at runtime (no restart, no shell access on the server) and shows up in the UI; an env var is invisible and requires a redeploy. New feature toggles and tunables (diagnostics, thresholds, worker knobs) must be added as settings with a control on the relevant settings page. Reserve environment variables for deploy/infra bootstrap that must be known before the DB is reachable — port, `MAPLE_SQLITE_PATH`, process role, secrets. (Existing env-gated diagnostics like `MAPLE_DIAG_EVENTLOOP` should migrate to settings when next touched, not be extended.)
- **Ongoing per-asset work is a pipeline stage, not a job or a settings-page button.** Anything whose job is "eventually, every eligible asset gets property X" — generate a derivative, mirror it somewhere, compute a metric — belongs in `src/api/src/workers/stages/` as a `defineStage()` stage (`workers/stage-config.ts`, `workers/run-stage.ts`), the same shape as `exif`, `thumb`, `describe`, `geocode`. A stage gets pause/resume, concurrency, retry/backoff, dead-letter, and a live progress row on Settings → Workers for free from that generic machinery; a one-off job (`job-runner/`) or a bespoke settings-page trigger button reimplements a worse version of the same thing and is invisible to the operator anywhere else. Registering a stage takes three additions: the stage file itself, exporting its definition and a `start<Name>Stage()` that calls `runStage`; its name in `ALL_STAGE_NAMES` (`workers/stages/stage-names.ts` — this is what makes existing assets retroactively eligible and what the generic `/api/workers/status` progress counters key off); and its `{ definition, start }` entry in `stageRegistrations` (`workers/stages/manifest.ts`), which is what the orchestrator boots (`stageManifest` is derived from it, and the type check refuses a name without an entry). For a clean label rather than the generic fallback, add a `STAGE_META` entry in the web app's `workers-stage-meta.ts`. A stage whose usefulness depends on external configuration the operator hasn't necessarily set yet (an API key, a self-hosted service URL) starts `pausedOnFirstBoot: true` (see `geocode.ts`) rather than silently marking every asset done before that configuration exists — a version-gated stage's `{ skip }` / `{ wrote }` / `{ patch }` return marks that asset permanently handled for the stage, so "not configured yet" must never reach that return path.

  Reserve jobs (`job-runner/`, e.g. `batch_jpeg_export`, `pano_stitch`, run on Temporal) for genuinely one-off, user-selected actions bounded to a specific request — export these N chosen photos, stitch this specific panorama — where there's no general "make every asset eventually satisfy this" backlog to keep working through. Operator one-shots — "Reconcile now", "Run clustering", a folder scan — are job kinds too (`mirror_reconcile`, `people_cluster`, `folder_scan`), but on a second lane, the `maple-operations` task queue (`job-runner/operation-queue.ts`), so they never queue behind a user's export or stitch; the database admits one active operation per kind (per folder for scans). A run-now button for a scheduled maintenance task is not a job: it is a forced request in `workers/maintenance/run-now.repo.ts`.

## Code commenting & token efficiency

- **Default to writing ZERO inline comments.** Code must be self-documenting through expressive variable, type, and function names.
- **STRICTLY PROHIBITED:** Line-by-line narration, mechanical restatements (e.g., `// filter users` above `.filter()`), or beginner pseudo-code annotations.
- **Permitted exceptions:** Include a single-line comment ONLY when the "WHY" is non-obvious—such as an external API quirk, subtle mathematical invariant, concurrency hazard, or performance workaround.
- **Type definitions and function signatures should convey intent;** do not duplicate parameter types or return descriptions in docstrings unless requested.
- **Never wrap code blocks in conversational preamble, recaps, or compliance statements.**

## Notes

- macOS builds use the `My Mac` destination, not a simulator UDID.
- System permission dialogs (camera, files, photos) can't be dismissed by automation. Handle them manually on first run.
- For menu-bar items and other system UI, fall back to `osascript`.
- The Xcode app target uses `GENERATE_INFOPLIST_FILE = YES`. To set Info.plist keys, add `INFOPLIST_KEY_*` build settings in `project.pbxproj` — do not create an `Info.plist` file.

## What lives where

| If you need to…                           | Read this                                                                                    |
| ----------------------------------------- | -------------------------------------------------------------------------------------------- |
| Decide what a feature should do           | `docs/features.md`                                                                           |
| Decide how a screen should look or behave | `docs/unified-component-catalog.md` + `docs/design/maple-ui/components/`                     |
| Look up a color, font, or spacing token   | `src/raw-pipeline/raw-core/src/ui_tokens.rs` (source of truth; generated into Swift/TS/SCSS) |
| Look up the sidecar XMP schema            | `docs/xmp-canonical-format.md`                                                               |
| Pick a pattern for an Angular component   | `docs/best-practices.md` § "Angular"                                                         |
| Pick a pattern for a Swift view           | `docs/best-practices.md` § "Swift"                                                           |
| Add a cache                               | `docs/caching.md`                                                                            |
| Understand the render pipeline            | `docs/pipeline.md`                                                                           |
| Add or change a parity gate               | `docs/testing.md`                                                                            |
