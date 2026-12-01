// swift-tools-version: 6.1
// Maple native — local Swift package hosting the shared domain core.
//
// This package is consumed two ways:
//   1. By Maple.xcodeproj (the App Store target) as a local package reference.
//   2. Standalone via `swift build` / `swift test` for CI and headless runs.
//
// Scope per docs/spec/12-maple-apps-spec.md § 09:
//   - MapleCore wraps the RawPipeline.xcframework (built from raw-ffi) and
//     exposes the EditSession / ImageEditPipeline / XMPSidecarStore surface.
//   - The Xcode App target in ../.. owns the SwiftUI shell, entitlements,
//     and asset catalog; it depends on MapleCore via this package.
//   - No executable product here — the app is an Xcode target, not SPM.

import PackageDescription

let package = Package(
  name: "MapleCore",
  platforms: [
    .macOS(.v14),
    .iOS(.v17),
  ],
  products: [
    .library(name: "MapleCore", targets: ["MapleCore"]),
    .library(name: "MapleEditModel", targets: ["MapleEditModel"]),
    .library(name: "MapleFormats", targets: ["MapleFormats"]),
    .library(name: "MapleRender", targets: ["MapleRender"]),
    .library(name: "MapleSources", targets: ["MapleSources"]),
    .library(name: "MapleSourceSMB", targets: ["MapleSourceSMB"]),
    .library(name: "MapleSourcePhotos", targets: ["MapleSourcePhotos"]),
    .library(name: "MapleSourceImmich", targets: ["MapleSourceImmich"]),
    .library(name: "MapleLibrary", targets: ["MapleLibrary"]),
    .library(name: "MapleImmichKit", targets: ["MapleImmichKit"]),
  ],
  dependencies: [
    // AMSMB2 — Swift SMB 2/3 client (MIT license; review before App Store submission).
    .package(path: "../../third_party/AMSMB2"),
    // Live AI editing bridge: the existing socket wire protocol and
    // macOS app-owned MCP HTTP endpoint. The standalone stdio executable
    // remains available without RawPipeline.
    .package(path: "../MapleMCP"),
  ],
  targets: [
    // Immich (self-hosted photo server) HTTP client (#6259). Foundation only,
    // nothing else.
    .target(name: "MapleImmichKit"),
    // Edit values: adjustment, mask, crop and tone-curve models plus the generated
    // constants. Foundation and CoreGraphics only.
    .target(name: "MapleEditModel"),
    // XMP sidecars, metadata and capture-date readers, the on-share derivative
    // layout, and the asset and image-source contracts every layer above shares.
    .target(
      name: "MapleFormats",
      dependencies: ["MapleEditModel", "RawPipeline"],
      // The iOS RawPipeline slice statically links ONNX Runtime, which is C++.
      linkerSettings: [.linkedLibrary("c++")]
    ),
    // The editor core: RAW bridge, pipeline renderer, render actor, GPU live path,
    // edit session, editor state, caches, exporter and panorama.
    .target(
      name: "MapleRender",
      dependencies: ["MapleEditModel", "MapleFormats", "RawPipeline"],
      resources: [
        // .metal files are CoreImage CIKernel sources, NOT standard
        // Metal libraries. They are read verbatim at runtime via
        // Bundle.module and compiled through CIKernel(source:) —
        // Xcode must not attempt a build-time Metal compile (would
        // fail: these use the coreimage:: namespace). `.copy` is
        // correct here; `.process` triggers the failing compile.
        .copy("Metal"),
        // Canonical built-in presets (#1115) — the SAME file the
        // web mirrors (parity-pinned by the API-side
        // builtin-presets-parity test). Read via Bundle.module in
        // PresetStore.
        .copy("Resources/builtin-presets.json"),
      ],
      linkerSettings: [.linkedLibrary("c++")]
    ),
    // Local sources: the filesystem source, bookmarks, the folder watcher, local file
    // operations, trash, RAW+JPEG stacking and Maple ID derivation.
    .target(
      name: "MapleSources",
      dependencies: ["MapleEditModel", "MapleFormats", "RawPipeline"],
      linkerSettings: [.linkedLibrary("c++")]
    ),
    // One module per backend, each on top of MapleSources.
    .target(
      name: "MapleSourceSMB",
      dependencies: ["MapleSources", .product(name: "AMSMB2", package: "AMSMB2")]
    ),
    .target(name: "MapleSourcePhotos", dependencies: ["MapleSources"]),
    .target(name: "MapleSourceImmich", dependencies: ["MapleSources", "MapleImmichKit"]),
    // The library: grid items and filters, the session buffer, the browse and batch
    // view models, saved folders and last-source restore. It sits on the render
    // module and every source backend, since browsing opens sessions on any of them.
    .target(
      name: "MapleLibrary",
      dependencies: [
        "MapleEditModel",
        "MapleFormats",
        "MapleImmichKit",
        "MapleRender",
        "MapleSourceImmich",
        "MapleSourcePhotos",
        "MapleSourceSMB",
        "MapleSources",
        "RawPipeline",
      ]
    ),
    .target(
      name: "MapleCore",
      dependencies: [
        "MapleEditModel",
        "MapleFormats",
        "MapleImmichKit",
        "MapleLibrary",
        "MapleRender",
        "MapleSourceImmich",
        "MapleSourcePhotos",
        "MapleSourceSMB",
        "MapleSources",
        "RawPipeline",
        .product(name: "AMSMB2", package: "AMSMB2"),
        .product(name: "MapleAgentWire", package: "MapleMCP"),
        .product(name: "MapleMCPHTTP", package: "MapleMCP", condition: .when(platforms: [.macOS])),
      ],
      // The iOS RawPipeline slice statically links ONNX Runtime, which is C++.
      linkerSettings: [.linkedLibrary("c++")]
    ),
    // Binary dependency — RawPipeline.xcframework lives outside the package
    // so the Xcode project can link the same binary directly.
    .binaryTarget(
      name: "RawPipeline",
      path: "../../Frameworks/RawPipeline.xcframework"
    ),
    .testTarget(
      name: "MapleCoreTests",
      dependencies: [
        "MapleCore",
        "MapleImmichKit",
        .product(name: "MapleAgentWire", package: "MapleMCP"),
        .product(name: "MapleMCPHTTP", package: "MapleMCP", condition: .when(platforms: [.macOS])),
      ],
      resources: [
        .copy("Fixtures/preview-path-contract.json"),
        .copy("Fixtures/smb/publication_proxy.py"),
        // Tiny 2³ `.mlut` fixture for `FilmLutStoreTests` (#2683,
        // Task 10) — a whole-directory `.copy` lands at the bundle
        // root as `film-luts/`, matching `FilmLutStore`'s
        // `subdirectory: "film-luts"` lookup.
        .copy("Fixtures/film-luts"),
        // Portrait fixture for PersonSkinMaskServiceTests (#3273),
        // downsized to a 1024px long edge — matching the ~1MP develop
        // PersonSkinMaskService actually receives in production.
        .copy("Fixtures/portrait-skin-test.png"),
        // Shared layer-stack fixture (#3274) — the same JSON
        // test-fixtures/local-adjustments/layer-stack.json pins
        // raw-core's flat-record writer against; kept in this repo's
        // copy verbatim (`cp`, not a symlink — SPM resources don't
        // follow symlinks reliably across platforms).
        .copy("Fixtures/layer-stack.json"),
        // Byte-identical mirror of test-fixtures/live-photo-pairing/cases.json (#5544), so the
        // staged CI package finds the corpus; the API suite asserts the two stay identical.
        .copy("Fixtures/live-photo-pairing.json"),
        // Byte-identical mirror of test-fixtures/removal (#5159); whole-directory
        // copy keeps calibration/ as a subdirectory, like film-luts.
        .copy("Fixtures/removal"),
        // Built by raw-core's test_support::synth_dng_preview::dng_with_jpeg_preview.
        .copy("Fixtures/camera-preview"),
      ]
    ),
  ],
  // The sources predate Swift 6 strict concurrency.
  swiftLanguageModes: [.v5]
)
