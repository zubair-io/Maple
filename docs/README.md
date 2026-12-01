# Maple documentation

Every document in this directory describes the code as it is in the tree today. Nothing here is a plan, a ticket, or a status report: work to do lives in GitHub Issues (Files and KTLO project boards), and design history lives in git. If a doc and the code disagree, the code is right and the doc is a bug — fix it in the same PR.

## Start here

| Doc                                              | Read it to…                                                                                                                                                 |
| ------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [architecture.md](architecture.md)               | See every deploy unit, how the one Rust core reaches each of them, the data model, the two-phase render, and the codegen single-sourcing.                   |
| [features.md](features.md)                       | Know what the product does today, surface by surface, with a per-platform matrix of what ships where.                                                       |
| [best-practices.md](best-practices.md)           | Match house style in Rust, Swift/SwiftUI, Angular, and the Bun API before you write code.                                                                   |
| [testing.md](testing.md)                         | Run or add a gate: every CI workflow, every harness script, the colour budget ratchet, and the fixture setup.                                               |
| [capability-registry.md](capability-registry.md) | **Generated** — every editor capability's `core` / `integrated` / `released` state, computed from the qualification evidence on disk.                       |
| [camera-support.md](camera-support.md)           | **Generated** — every camera body's `qualified` / `profiled` / `matrix-only` / `decode-only` / `unsupported` tier and its lens axis, computed the same way. |

[Export recipes and batch delivery](export-recipes.md) documents saved recipes, supported encoders, Web/Windows/CLI/API consumers, and recovery.

[Stable releases](releases.md) covers tagging the current version, the next-version PR, TestFlight handoff, and recovery.

## Core and pipeline

The [native Linux shell](../src/linux/README.md) documents its Rust UI, local and
cloud editor, build/package commands and current qualification limits.

| Doc                                                  | Covers                                                                                                                                                                                             |
| ---------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [pipeline.md](pipeline.md)                           | The Rust workspace: decode, the develop chain stage by stage, the capture-first split, colour management, the view transform, the wgpu/WGSL GPU path, FFI and WASM surfaces, `maple-cli`, codegen. |
| [xmp-canonical-format.md](xmp-canonical-format.md)   | The sidecar contract shared by the Rust, Swift, TypeScript, and C# implementations: namespaces, byte-canonical form, every field, tone curves, passthrough, versioning, and the round-trip tests.  |
| [auto-preview-coverage.md](auto-preview-coverage.md) | Which embedded camera preview Auto Profile fits against, per camera, how to audit a library with `maple-cli preview-coverage`, and what each client shows when no preview exists (#5458).          |
| [lens-profiles.md](lens-profiles.md)                 | Imported LCP lens profiles (#2435): matching rules, the supported calibration model, the `papp:LensProfile` reference and how Self Hosted restores it for renders.                                 |
| [zoom.md](zoom.md)                                   | The shared `pixelScale` zoom model, fast/refine render targets, the native-detail tile path, and the gated deep-zoom tile compositor.                                                              |
| [pano.md](pano.md)                                   | Panorama stitching in `maple-pano`: stages, ONNX models, the C ABI, and how Apple and the server drive it.                                                                                         |
| [caching.md](caching.md)                             | Every cache on every platform, what keys it, and what invalidates it, including the `.maple/` folder cache shared across devices.                                                                  |
| [performance.md](performance.md)                     | **Generated** — the committed per-device slider-tick, cold-open, and export benchmark table, the recording method and its caveats, and the local-only regression ratchet.                          |

## Platforms

| Doc                                                    | Covers                                                                                                                                                                |
| ------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [apple.md](apple.md)                                   | The Xcode project and its local-only app, the three local packages, the xcframework build, the render path, sources, and the UI test harnesses.                       |
| [apple-modules.md](apple-modules.md)                   | The Swift modules another app can import: what each holds, what each may import, and the least code to present the editor and the library.                            |
| [web.md](web.md)                                       | The Angular workspace: the `maple-syrup` app, the `maple-ui` and `maple-common` libraries, the render worker, WASM build and sync, service worker, tests, deployment. |
| [windows.md](windows.md)                               | The WinUI 3 shell, its P/Invoke surface onto the Rust core, File Explorer integration, tests, and CI.                                                                 |
| [Android](../src/android/README.md)                    | The native Compose phone/tablet app, JNI pipeline, sources, non-destructive sidecars, Browse selection and recoverable batch paste, builds and device qualification.  |
| [Android distribution](../src/android/DISTRIBUTION.md) | Android build prerequisites, ABI packaging, signing, Play publication and CI device qualification.                                                                    |

## Maple server (moved to Just Maple)

The Self Hosted server and its web app now live in the GitLab repository `maple/just-maple` (#6301). These documents describe that server; they stay here only until they move into that repository, and the code they cite is no longer in this tree.

| Doc                                            | Covers                                                                                                                                                                                        |
| ---------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [api.md](api.md)                               | The Bun + Elysia server: process model, the SQLite library database, auth, library addressing, filesystem layout, native FFI, Cloudflare, the in-process search engine, settings, operations. |
| [cloud-backup.md](cloud-backup.md)             | Self Hosted folder/Google Drive backup setup, OAuth trust, hosted relay deployment, Trash and purge obligations, recovery, and the provider contract.                                         |
| [server-api.md](server-api.md)                 | The HTTP route reference, generated from the route sources with auth tier and parameters.                                                                                                     |
| [sqlite-schema.md](sqlite-schema.md)           | The library schema: table layout, the key-type decision, every query pattern mapped to the index that serves it, and the migration runner.                                                    |
| [indexer-enrichment.md](indexer-enrichment.md) | The discover sweep, the stage runner, every registered stage, the job runner, search indexing, and face clustering.                                                                           |
| [temporal.md](temporal.md)                     | How the worker tier runs its background work on Temporal: the lanes, what the Temporal UI shows, outages, crash recovery, one namespace per server, configuration and running a server.       |

## Operations and CI

| Doc                                                        | Covers                                                                                                 |
| ---------------------------------------------------------- | ------------------------------------------------------------------------------------------------------ |
| [ci/muse-pr-review-runner.md](ci/muse-pr-review-runner.md) | The Proxmox CT 126 runner setup, its dedicated label, repo-only registration, and Muse review routing. |

## Design system

| Doc                                                          | Covers                                                                                                                                                                                         |
| ------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [unified-component-catalog.md](unified-component-catalog.md) | The Maple UI catalog: every atom, molecule, and organism with its web / Apple / Windows implementation status.                                                                                 |
| [design/airport/](design/airport/README.md)                  | Airport 2, the design system Maple and the Just Maple client share: principles, colour, type, Panorama, Explorer, cards and photo rules, and where the generated tokens live.                  |
| [design/airport-token-gaps.md](design/airport-token-gaps.md) | Facts for the Airport pass on Apple: every editor value that differs from the nearest generated token, the Pro palette against the generated set, and how many colours views state themselves. |
| [design/maple-ui/components/](design/maple-ui/components/)   | One contract per component. These files are load-bearing: `tools/check-maple-ui-contracts.sh` lints them in CI and `maple-syrup` serves them on its `/maple-ui` gallery page.                  |
| [design/responsive-program/](design/responsive-program/)     | The responsive web program's per-surface design notes (phone shell, grid, loupe, editor, inspector, search, settings) and the tool-glyph sheets that source comments cite.                     |

## Strategy

`docs/strategy/milestones/` is the one deliberate exception to "no plans, tickets, or status" below: forward-looking milestone design specs that a GitHub epic and its sub-issues cite by path, describing intended work rather than the code as it stands today.

| Doc                                                                                                    | Covers                                                                                                                                                                                   |
| ------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [strategy/milestones/m1-release-contract.md](strategy/milestones/m1-release-contract.md)               | Milestone 13 · Release Contract & Qualification: per-ticket scope, sequencing, and open decisions.                                                                                       |
| [strategy/milestones/m2-global-workflow.md](strategy/milestones/m2-global-workflow.md)                 | Milestone 14 · Complete Global Editing Workflow (epic #2444): sampled/preset white balance, the lens resolver, batch sync, variants/snapshots/history, and export recipes.               |
| [strategy/milestones/m3-local-adjustments.md](strategy/milestones/m3-local-adjustments.md)             | Milestone 15 · Local Adjustments & Repair: the masking cluster and the Local AI Inpainting epic, sequencing, and open decisions.                                                         |
| [strategy/milestones/m3-skin-tone-vectorscope.md](strategy/milestones/m3-skin-tone-vectorscope.md)     | Milestone 15 slice: the skin-tone vectorscope, the person skin mask, the per-mask hue control, and the GPU scope statistic that feeds the scope without a pixel readback, macOS first.   |
| [strategy/milestones/m3-ai-masks.md](strategy/milestones/m3-ai-masks.md)                               | Milestone 15 slice (#361): the AI subject/sky mask design — settled subject path by reference, sky model/storage/latency decisions, recipe + digest contracts, implementation remainder. |
| [strategy/milestones/m4-color-output.md](strategy/milestones/m4-color-output.md)                       | Milestone 16 · Color & Output Qualification: the C0–C5 evidence suite, the camera/lens support-tier registry, and the Neutral/Camera Match/Auto Tone/Auto Look rendering modes.          |
| [strategy/milestones/m5-workflow-expansion.md](strategy/milestones/m5-workflow-expansion.md)           | Milestone 17 · Professional Workflow Expansion (epic #2447/#2442): the decision framework for choosing the next adjacent professional workflow from evidence.                            |
| [strategy/milestones/m6-native-to-web-editor-ui.md](strategy/milestones/m6-native-to-web-editor-ui.md) | Milestone 18 design spec: the editor surface/interaction parity manifest, the IA port, the command router, and the acceptance gates that bring the web editor to native-editor parity.   |

## Conventions for editing these docs

- Derive from code, cite paths. Name the file that implements a mechanism; never cite line numbers.
- No plans, tickets, or status. If it is work to do, open an issue.
- Keep the filenames stable. Source comments cite `architecture.md`, `best-practices.md`, `caching.md`, `indexer-enrichment.md`, `xmp-canonical-format.md`, `zoom.md`, and the component contracts by path.
- Markdown is formatted by Prettier with the repo config (`src/web/.prettierrc`); `bun run format` in `src/web` fixes the files a branch changes.
