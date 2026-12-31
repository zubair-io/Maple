// PanoMergeView.swift — Panorama merge view with options, progress, and results.
//
// Presented when the user taps "Merge to panorama…" from the multi-select
// action bar.  Driven by `PanoMergeSession` (MapleCore). Wired to
// `RustPanoStitcher` (M4, #1234) via AppShell; the real stitch runs and
// the output PNG is imported into the library (M5) when the user taps Done.
//
// iPhone and iPad: a full-screen cover, so no swipe closes it by accident;
// Mac: a sheet whose Escape and click-away are held off while closing would
// lose work (#5662). Cancel/Done return to browse; closing with a running or
// finished stitch asks first (PanoMergeSession.closingDiscardsWork).
//
// Merge never downloads anything (#4554): the stitcher uses the classical
// matcher unless Settings → Pano opted into the ML matcher and it is
// installed. An opted-in ML matcher that is missing or fails to load runs
// classical instead (#5487); PanoMatcherNote says so under the preview and
// the result and offers Settings → Pano via `onOpenPanoSettings` (AppShell
// dismisses this view and opens that tab).
//
// Quick preview (#4579): opening the sheet with two or more frames starts a
// low-resolution preview (PanoPreviewSection), pinned above the scrolling
// options with Edges last (#5609); option changes re-run it. The
// preview's solved alignment stays in the session, and "Create Panorama"
// hands it to the full stitch so matching is not repeated.
//
// Output size (#5454): on iPhone and iPad, PanoOutputSizeSection offers a
// smaller output when the preview says full resolution would not fit.
//
// Frames from Photos have no file the stitcher can read, so the sheet says so
// rather than failing mid-stitch.
//
// Ticket: #1236 / Part of #1234 / #1241 / #4554 / #4579 / #5454 / #5486 / #5662

import MapleCanvasUI
import MapleLibrary
import MapleUI
import SwiftUI

#if os(macOS)
  import AppKit
#endif

// MARK: - PanoMergeView

public struct PanoMergeView: View {
  let assets: [AssetRef]
  /// URL-less frames (PhotoKit) load their thumbnails through it.
  let source: (any ImageSource)?
  let session: PanoMergeSession
  let onDismiss: () -> Void
  /// Called when the user taps Done after a successful stitch. The library
  /// caller (AppShell) uses this to inject the result into BrowseViewModel
  /// (M5 of #1234) before dismissing the sheet.
  var onComplete: ((PanoResult) -> Void)? = nil
  /// Called from PanoMatcherNote's "Set Up in Settings → Pano". AppShell
  /// dismisses this view and opens Settings on the Pano tab. (#1241, #5487)
  var onOpenPanoSettings: (() -> Void)? = nil

  public init(
    assets: [AssetRef],
    source: (any ImageSource)?,
    session: PanoMergeSession,
    onDismiss: @escaping () -> Void,
    onComplete: ((PanoResult) -> Void)? = nil,
    onOpenPanoSettings: (() -> Void)? = nil
  ) {
    self.assets = assets
    self.source = source
    self.session = session
    self.onDismiss = onDismiss
    self.onComplete = onComplete
    self.onOpenPanoSettings = onOpenPanoSettings
  }

  @State private var thumbnails = ThumbnailProvider.local()
  /// The sheet's height, which caps the pinned preview.
  @State private var sheetHeight: CGFloat = 0
  @State private var confirmsDiscard = false
  @State private var closeAfterDiscard: (() -> Void)?

  public var body: some View {
    NavigationStack {
      Form {
        inputFramesSection
        photosFramesSection
        optionsSection
        PanoOutputSizeSection(session: session)
        if session.stitcher.supportsEdges { PanoEdgesSection(session: session) }

        switch session.state {
        case .idle:
          EmptyView()
        case .finishingAlignment, .running:
          EmptyView()
        case .done(let result):
          resultSection(result: result)
        case .error(let stitchError):
          errorSection(stitchError: stitchError)
        }
      }
      .formStyle(.grouped)
      .safeAreaInset(edge: .top, spacing: 0) {
        PanoPreviewSection(
          session: session,
          needsRawFrames: session.framesNotRaw(assets),
          stitchProgress: session.stitchProgress(),
          maxImageHeight: PanoPreviewLayout.maxImageHeight(sheetHeight: sheetHeight),
          onRetry: { session.preview(assets: assets) },
          onOpenPanoSettings: guardedOpenPanoSettings
        )
      }
      .onGeometryChange(for: CGFloat.self) {
        $0.size.height
      } action: {
        sheetHeight = $0
      }
      .task { session.preview(assets: assets) }
      .interactiveDismissDisabled(session.closingDiscardsWork)
      .confirmationDialog(
        session.isRunning ? "Stop and discard this panorama?" : "Discard this panorama?",
        isPresented: $confirmsDiscard,
        titleVisibility: .visible
      ) {
        Button(session.isRunning ? "Stop and Discard" : "Discard", role: .destructive) {
          closeAfterDiscard?()
        }
        Button("Keep Working", role: .cancel) {}
      } message: {
        Text(
          session.isRunning
            ? "The stitch in progress will be stopped."
            : "This panorama has not been added to your library yet. Tap Done to keep it.")
      }
      .navigationTitle("Merge Panorama")
      #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
      #endif
      .toolbar {
        ToolbarItem(placement: .cancellationAction) {
          Button("Cancel") { close(then: onDismiss) }
            .keyboardShortcut(.cancelAction)
            .accessibilityLabel("Cancel panorama merge and return to browse")
        }
        ToolbarItem(placement: .confirmationAction) {
          if session.isRunning {
            Button("Stop") {
              session.cancel()
            }
            .accessibilityLabel("Stop the in-progress stitch")
          } else if case .done(let result) = session.state {
            Button("Done") {
              // M5: inject the result into the library before dismissing.
              onComplete?(result)
              onDismiss()
            }
            .accessibilityLabel("Add panorama to library and return to browse")
          } else {
            Button("Create Panorama") {
              session.start(assets: assets)
            }
            .disabled(assets.count < 2 || blockedByPhotosFrames || session.framesNotRaw(assets))
            .accessibilityLabel(
              session.alignment == nil
                ? "Create the full panorama from \(assets.count) selected frames"
                : "Create the full panorama from \(assets.count) selected frames, reusing the preview's alignment"
            )
          }
        }
      }
    }
  }

  // MARK: - Closing (#5662)

  private var guardedOpenPanoSettings: (() -> Void)? {
    onOpenPanoSettings.map { open in { close(then: open) } }
  }

  private func close(then action: @escaping () -> Void) {
    if session.closingDiscardsWork {
      closeAfterDiscard = action
      confirmsDiscard = true
    } else {
      action()
    }
  }

  // MARK: - Frames from Photos

  private var blockedByPhotosFrames: Bool { session.framesMissingOnDevice(assets) }

  @ViewBuilder
  private var photosFramesSection: some View {
    if blockedByPhotosFrames {
      Section {
        Text(
          "Frames from your Photos library can’t be merged here yet. Export them to Files, then merge them from there."
        )
        .font(.caption)
        .accessibilityIdentifier("pano-photos-frames-unsupported")
      }
    }
  }

  // MARK: - Sections

  private var inputFramesSection: some View {
    Section {
      ScrollView(.horizontal, showsIndicators: false) {
        HStack(spacing: 8) {
          ForEach(assets) { asset in
            VStack(spacing: 4) {
              PhotoThumbnailCell(
                item: PhotoGridItem(local: asset, source: source, overlays: GridCellOverlays()),
                provider: thumbnails,
                displayMode: .fill
              )
              .frame(width: 64, height: 64)
              Text(asset.displayName)
                .font(.caption2)
                .lineLimit(1)
                .frame(width: 64)
                .foregroundStyle(.secondary)
            }
            .accessibilityElement(children: .combine)
            .accessibilityIdentifier("pano-frame-\(asset.displayName)")
            .accessibilityLabel("Input frame: \(asset.displayName)")
          }
        }
        .padding(.vertical, 8)
      }
    } header: {
      Text("\(assets.count) Frames Selected")
    }
  }

  private var optionsSection: some View {
    Section {
      // Retention picker
      Picker(
        "Retention",
        selection: Binding(
          get: { session.options.retention },
          set: { session.options.retention = $0 }
        )
      ) {
        ForEach(PanoOptions.Retention.allCases, id: \.self) { r in
          Text(r.displayName).tag(r)
        }
      }
      .disabled(session.isRunning)
      .accessibilityLabel("Retention mode")

      Text(session.options.retention.helpText)
        .font(.caption)
        .foregroundStyle(.secondary)

      // Local alignment picker
      Picker(
        "Local Alignment",
        selection: Binding(
          get: { session.options.localAlign },
          set: { session.options.localAlign = $0 }
        )
      ) {
        ForEach(PanoOptions.LocalAlign.allCases, id: \.self) { a in
          Text(a.displayName).tag(a)
        }
      }
      .disabled(session.isRunning)
      .accessibilityLabel("Local mesh alignment mode")

      Text(session.options.localAlign.helpText)
        .font(.caption)
        .foregroundStyle(.secondary)

      // Strategy picker
      Picker(
        "Geometry",
        selection: Binding(
          get: { session.options.strategy },
          set: { session.options.strategy = $0 }
        )
      ) {
        ForEach(PanoOptions.Strategy.allCases, id: \.self) { s in
          Text(s.displayName).tag(s)
        }
      }
      .disabled(session.isRunning)
      .accessibilityLabel("Panorama geometry strategy")

      Text(session.options.strategy.helpText)
        .font(.caption)
        .foregroundStyle(.secondary)

    } header: {
      Text("Options")
    }
  }

  @ViewBuilder
  private func resultSection(result: PanoResult) -> some View {
    Section {
      HStack {
        MuiIcon(name: "check_circle", size: .sm, filled: true)
          .foregroundStyle(.green)
          .imageScale(.large)
          .accessibilityHidden(true)
        VStack(alignment: .leading, spacing: 2) {
          Text("Panorama complete")
            .font(.subheadline.weight(.medium))
          Text(result.outputURL.lastPathComponent)
            .font(.caption)
            .foregroundStyle(.secondary)
        }
      }
      .padding(.vertical, 4)

      Text(result.reportSummary)
        .font(.caption)
        .foregroundStyle(.secondary)

      PanoMatcherNote(
        matcher: result.matcher, onThisDevice: session.stitcher.runsInDeviceMemory,
        onOpenPanoSettings: guardedOpenPanoSettings)

      if let reason = result.edges?.boundaryWarpReason {
        HStack(alignment: .firstTextBaseline, spacing: MuiTokens.spacingXs) {
          MuiIcon(name: "info", size: .sm, color: MuiTokens.warn)
            .accessibilityHidden(true)
          MuiText(reason, variant: .body, color: .warning)
        }
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("pano-boundary-warp-result-reason")
      }

      // M5 (complete): tapping Done (toolbar) calls onComplete which
      // hands outputURL to BrowseViewModel.injectPanoResult — the
      // panorama appears in the library grid and is auto-selected.
      // "Show in Finder" is macOS-only: there is no Finder on iOS.
      #if os(macOS)
        Button("Show in Finder") {
          NSWorkspace.shared.activateFileViewerSelecting([result.outputURL])
        }
        .accessibilityLabel("Reveal panorama output in Finder")
      #endif
    } header: {
      Text("Result")
    }
  }

  @ViewBuilder
  private func errorSection(stitchError: PanoMergeSession.StitchError) -> some View {
    Section {
      HStack(alignment: .top, spacing: 10) {
        MuiIcon(name: "warning", size: .sm, filled: true)
          .foregroundStyle(.red)
          .imageScale(.large)
          .accessibilityHidden(true)
        VStack(alignment: .leading, spacing: 4) {
          Text("Merge failed")
            .font(.subheadline.weight(.medium))
            .accessibilityLabel("Panorama merge failed")
          Text(stitchError.message)
            .font(.caption)
            .foregroundStyle(.secondary)
        }
      }
      .padding(.vertical, 4)

      Button("Try Again") {
        session.reset()
        session.start(assets: assets)
      }
      .accessibilityLabel("Retry the panorama merge with the same settings")
    } header: {
      Text("Error")
    }
  }
}

// MARK: - Preview

#if DEBUG
  #Preview("Idle") {
    PanoMergeView(
      assets: (0..<6).map { AssetRef.preview(displayName: "IMG_\($0).dng") },
      source: nil,
      session: PanoMergeSession(stitcher: MockPanoStitcher()),
      onDismiss: {}
    )
  }
#endif
