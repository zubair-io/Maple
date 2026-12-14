// MapleApp.swift — Entry point: SwiftUI App with three-column shell.
//
// Mac/iPad: NavigationSplitView (AppShell).
// iPhone: TabView collapse in AppShell.

import CoreText
import MapleLibraryUI
import MapleEditorUI
import MapleCore
import MapleUI
import SwiftUI

#if canImport(UIKit)
  import UIKit
#endif

@main
struct MapleApp: App {
  @Environment(\.scenePhase) private var scenePhase

  init() {
    LaunchTimeline.shared.mark(.appInit)
    StallWatchdog.shared.start()
    HangDiagnosticsLog.shared.start()
    Self.registerBundledFonts()
    Self.installMemoryPressureObserver()
    // #5555: panorama scratch a killed run left behind.
    Task.detached(priority: .utility) { RustPanoStitcher.sweepLeftoverScratch() }
    // #1338 — MUST run on the main thread, before any GpuLiveSession
    // actor could read CanvasColorSpace.current: this is the one-time
    // UIScreen/NSScreen probe that seeds the P3-vs-sRGB default for an
    // unset Settings key. See CanvasColorSpace's file banner for why
    // this can't just be resolved lazily on first (possibly background-
    // thread) read.
    CanvasColorSpace.primeMainDisplayCapability()
    // #1740 M2 escape hatch — must run BEFORE the first Auto-Profile fit
    // (cold-open develop), so the Rust FFI's `MAPLE_AUTO1` env read sees
    // whichever of the two toggles (env var already present, or the
    // `-MapleAuto1 1` launch argument) restored the Auto 1.0 fit (Auto
    // 2.0 is the default since the M2 flip). See Auto1Flag's module doc
    // for why `open -n` needs the launch-argument form.
    Auto1Flag.propagateToProcessEnvironmentIfNeeded()
    #if os(iOS)
      // The phone opens on Library every launch (#4433). `cm.tab.shell` only
      // carries in-session switches, which arrive after this runs.
      UserDefaults.standard.set("library", forKey: "cm.tab.shell")
    #endif
    #if os(macOS)
      AgentBridgeController.shared.syncWithPreference()
      // #6209: copies a crashed run staged for the clipboard go as the model is created.
      Task { @MainActor in _ = AssetFileClipboard.shared }
    #endif

    #if DEBUG
      // Note: the Plan 1 AgX-kernel load assertion was retired when the
      // Rust FFI's `apply_scene_linear_chain` subsumed AgX (the Apple
      // Metal AgX kernel was deleted alongside the other 8 cheap-stage
      // kernels). The view transform now lives entirely on the Rust
      // path; if it fails to apply, the FFI returns an error rather
      // than a silent no-op.

      // UITest harness hook. The test driver launches the app with
      // `MAPLE_UITEST_FIXTURE=<basename>` (resolved against
      // `MAPLE_UITEST_FIXTURE_ROOT`, defaulting to the repo's
      // `test-fixtures/raws/`). AppShell consumes this on `.task`,
      // calls `BrowseViewModel.loadSingleAsset(url:)`, and auto-flips
      // into Full-image mode so the harness skips picker / folder
      // navigation. Spike A (2026-04-25) confirmed env vars survive
      // the macOS sandbox. See
      // .archived-plans/plans/2026-04-25-xcuitest-visual-harness.md.
      if let fixture = ProcessInfo.processInfo.environment["MAPLE_UITEST_FIXTURE"],
        !fixture.isEmpty
      {
        let root =
          ProcessInfo.processInfo.environment["MAPLE_UITEST_FIXTURE_ROOT"]
          ?? Self.defaultFixtureRoot()
        let url = URL(fileURLWithPath: root)
          .appendingPathComponent(fixture)
        if FileManager.default.fileExists(atPath: url.path) {
          MapleApp.uitestFixtureURL = url
        }
      }
    #endif
  }

  #if DEBUG
    /// Stashed by `init()` when `MAPLE_UITEST_FIXTURE` resolves to an
    /// existing file. AppShell consumes via `.task` on the macOS shell.
    /// Nil in production (the env var is read inside `#if DEBUG`).
    nonisolated(unsafe) static var uitestFixtureURL: URL?

    /// Best-effort default for `MAPLE_UITEST_FIXTURE_ROOT`. Used only when
    /// the env var is unset; matches the layout the harness expects. The
    /// path walks up from the running app bundle to the repo root, but a
    /// CI runner with the test bundle elsewhere will set the env var
    /// explicitly per `xcodebuild test … MAPLE_UITEST_FIXTURE_ROOT=…`.
    private static func defaultFixtureRoot() -> String {
      // CWD when xcodebuild test launches Maple.app on macOS is
      // typically the working directory of the xcodebuild invocation,
      // but we don't rely on that — fall back to a path the harness
      // can override.
      return FileManager.default.currentDirectoryPath + "/test-fixtures/raws"
    }
  #endif

  var body: some Scene {
    WindowGroup {
      // GPU validation harness (#988), runtime-gated. Launch with
      // `MAPLE_GPU_DEBUG=1` to replace the shell with the wgpu/Metal
      // proof screen (parity readout + CAMetalLayer passthrough). Reuses
      // the same launch-environment pattern as the UITest fixture hook.
      if ProcessInfo.processInfo.environment["MAPLE_GPU_DEBUG"] == "1" {
        GpuDebugView()
      } else {
        appShell.providesStatusRegions()
      }
    }
    .commands { CanvasZoomCommands() }
    .onChange(of: scenePhase) { _, phase in
      StallWatchdog.shared.setForeground(phase != .background)
      if phase == .background { ThumbnailDiskCache.shared.saveHotTierIndex() }
    }
    #if os(macOS)
      // Full-bleed editor (#4 follow-up): a HIDDEN title bar keeps the macOS
      // traffic-light controls floating over the content, so the editor can
      // hide its toolbar (`.toolbar(.hidden, for: .windowToolbar)` in
      // EditorView) and run edge-to-edge WITHOUT losing the window controls.
      // With the previous `.titleBar` + `.unified` toolbar, hiding the toolbar
      // collapsed the unified title bar and took the traffic lights with it
      // (black strip). Browse still renders its toolbar via AppShellToolbar.
      .windowStyle(.hiddenTitleBar)
      .windowToolbarStyle(.unified(showsTitle: false))
      .defaultSize(width: 1280, height: 800)
    #endif

    #if os(macOS)
      Settings {
        NavigationStack {
          SettingsView()
        }
      }
    #endif
  }

  /// The normal app shell, extracted so the `MAPLE_GPU_DEBUG` debug-view branch
  /// in `body` can fall back to it without duplicating the modifier chain.
  @ViewBuilder
  private var appShell: some View {
    AppShell()
      .onOpenURL { url in
        // File URLs are opened documents ("Open With Maple",
        // `open -a`, drag-onto-dock) — they arrive with a
        // LaunchServices security-scope grant the sandboxed FFI
        // read needs, so route them to `DocumentOpenRouter` (#1589).
        // Custom-scheme URLs are `maple://image|source/{id}` deep
        // links — routed by the AppShell `.task` after
        // `restoreLastSource()` (cold start) and by an
        // `.onChange(of: DeepLinkRouter.shared.pendingDestination)`
        // observer (warm launch). Spec: docs/design/responsive-program/deep-links.md.
        if url.isFileURL {
          DocumentOpenRouter.shared.handle(url)
        } else {
          DeepLinkRouter.shared.handle(url)
        }
      }
  }

  /// Register bundled .ttf font faces with the OS so `Font.custom("…", size:)`
  /// resolves them. `INFOPLIST_KEY_UIAppFonts` exists in build settings (and
  /// is the spec's preferred path on iOS), but the Info.plist synthesizer
  /// for this Xcode/SDK pair does not emit the key into the built plist —
  /// the synthesizer recognizes only a fixed allowlist of `INFOPLIST_KEY_*`
  /// names and `UIAppFonts` is not on it as of Xcode 17 / SDK 26.4. macOS
  /// never had a synthesizer-supported font-registration key.
  ///
  /// Core Text registration sidesteps the plist path entirely and works on
  /// both platforms. `CTFontManagerRegisterFontsForURL` is idempotent per
  /// process; the error pointer is intentionally nil — we silently skip
  /// duplicate registrations.
  ///
  /// Files live under `Maple/Resources/Fonts/` in source; the filesystem-
  /// synchronized group flattens those into `Contents/Resources/` at build
  /// time, so the bundle lookup uses bare filenames.
  private static func registerBundledFonts() {
    let names = ["Lato-Light", "Lato-Regular", "Lato-Bold", "Lato-Black", "Merriweather-Bold"]
    for name in names {
      guard let url = Bundle.main.url(forResource: name, withExtension: "ttf") else {
        continue
      }
      CTFontManagerRegisterFontsForURL(url as CFURL, .process, nil)
    }
  }

  /// Forward memory-pressure / low-memory signals to every cache that
  /// holds hot in-memory entries, before the OS jettisons us. On macOS,
  /// `DispatchSource.makeMemoryPressureSource` fires at warn/critical; on
  /// iOS, `UIApplication.didReceiveMemoryWarningNotification`.
  ///
  /// Three responses fan out from the same signal (#2037 — broadened from
  /// thumbnails-only, which left the much larger rendered-preview and
  /// per-editor decoded/tile/GPU buffers resident under pressure):
  ///   * `ThumbnailLoader` — the grid's in-memory thumbnail cache (already
  ///     wired; small, already-bounded).
  ///   * `RenderedPreviewCache` — up to 20 full-viewport `CIImage`s; both
  ///     are process-wide singletons this observer can reach directly.
  ///   * `MemoryPressureSignal` — `AppShell.sessions` (the decoded-image
  ///     cache, deep-zoom tiles, and GPU-live session per open editor) is
  ///     plain SwiftUI `@State` with no handle reachable from here, so the
  ///     signal is bumped and `AppShell` observes it (mirrors the
  ///     `DeepLinkRouter` cross-layer idiom — see `MemoryPressureSignal`'s
  ///     header doc) and fans out to every INACTIVE session itself.
  private static func installMemoryPressureObserver() {
    let respond = {
      Task { await ThumbnailLoader.shared.handleMemoryPressure() }
      Task { await RenderedPreviewCache.shared.handleMemoryPressure() }
      Task { @MainActor in MemoryPressureSignal.shared.signalPressure() }
    }
    #if os(macOS)
      let src = DispatchSource.makeMemoryPressureSource(
        eventMask: [.warning, .critical],
        queue: .global(qos: .utility)
      )
      src.setEventHandler(handler: respond)
      src.resume()
      // Keep the source alive for the app lifetime — stash on a throwaway
      // static so ARC doesn't deallocate it.
      _memoryPressureSource = src
    #elseif canImport(UIKit)
      NotificationCenter.default.addObserver(
        forName: UIApplication.didReceiveMemoryWarningNotification,
        object: nil,
        queue: .main
      ) { _ in respond() }
    #endif
  }
}

#if os(macOS)
  private nonisolated(unsafe) var _memoryPressureSource: DispatchSourceMemoryPressure?
#endif
