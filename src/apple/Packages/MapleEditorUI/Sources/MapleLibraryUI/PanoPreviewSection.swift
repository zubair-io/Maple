// PanoPreviewSection.swift — The automatic low-resolution panorama preview in
// PanoMergeView (#4579), pinned above the scrolling options (#5609).
//
// The preview starts as soon as the sheet opens with two or more frames and
// re-runs (debounced, in PanoMergeSession) when an option changes. A fresh
// preview of a 21-frame set takes minutes, not milliseconds, so it always
// shows staged progress and keeps the previous image visible underneath.
//
// A full stitch that failed or finished is reported here too, where its
// progress was: the end of the options is usually scrolled out of view (#6914).

import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

#if os(macOS)
  import AppKit
#endif

struct PanoPreviewSection: View {
  let session: PanoMergeSession
  /// Some frames are not RAW, so no preview runs and none can be merged.
  var needsRawFrames = false
  /// The full stitch's progress; shown here, under the image, while it runs.
  var stitchProgress: PanoStitchProgress? = nil
  var maxImageHeight: CGFloat = PanoPreviewLayout.unmeasuredHeight
  let onRetry: () -> Void
  /// Runs the full stitch again after it failed.
  let onTryAgain: () -> Void
  var onOpenPanoSettings: (() -> Void)? = nil

  @State private var showsSeamEditor = false

  var body: some View {
    VStack(alignment: .leading, spacing: 8) {
      if needsRawFrames { rawFramesNote }
      if let preview = session.lastPreview {
        previewImage(preview)
        if finished == nil { matcherNote(preview.matcher) }
        if session.stitcher.supportsSeamEditing {
          MuiButton(
            label: "Edit Seam Regions", variant: .secondary, size: .sm,
            disabled: stitchProgress != nil || session.isRunning
          ) {
            showsSeamEditor = true
          }
          .accessibilityLabel("Edit panorama include and exclude seam regions")
          .accessibilityIdentifier("pano-seam-editor")
        }
      }
      if let stitchProgress {
        stitchStatus(stitchProgress)
      } else if let finished {
        completion(finished)
      } else if case .error(let error) = session.state {
        mergeFailure(error)
        if session.isPreviewing { status }
      } else {
        status
      }
      if stitchProgress == nil, finished == nil, let preview = session.lastPreview,
        !session.isPreviewing
      {
        Text(preview.alignmentOutcome.summary + " Create Panorama starts from this alignment.")
          .font(.footnote)
          .foregroundStyle(.secondary)
      }
    }
    .frame(maxWidth: .infinity, alignment: .leading)
    .padding(.horizontal)
    .padding(.vertical, 8)
    .background(.bar)
    .overlay(alignment: .bottom) { Divider() }
    .sheet(isPresented: $showsSeamEditor) {
      PanoSeamEditor(session: session)
    }
  }

  private var finished: PanoResult? {
    if case .done(let result) = session.state { return result }
    return nil
  }

  private func matcherNote(_ matcher: PanoMatcherOutcome) -> some View {
    PanoMatcherNote(
      matcher: matcher, onThisDevice: session.stitcher.runsInDeviceMemory,
      onOpenPanoSettings: onOpenPanoSettings)
  }

  /// Every stitcher writes into a folder of its own, usually beside the
  /// frames, so its name is what to look for after Done.
  static func savedLine(_ url: URL) -> String {
    let folder = url.deletingLastPathComponent().lastPathComponent
    return "Saved in the \(folder) folder as \(url.lastPathComponent)"
  }

  @ViewBuilder
  private func completion(_ result: PanoResult) -> some View {
    HStack(alignment: .top, spacing: 10) {
      MuiIcon(name: "check_circle", size: .sm, filled: true)
        .foregroundStyle(.green)
        .imageScale(.large)
        .accessibilityHidden(true)
      VStack(alignment: .leading, spacing: 4) {
        Text("Panorama complete")
          .font(.subheadline.weight(.medium))
        Text(Self.savedLine(result.outputURL))
          .font(.caption)
        Text(result.reportSummary)
          .font(.caption)
          .foregroundStyle(.secondary)
      }
    }
    .padding(.vertical, 4)
    .accessibilityElement(children: .combine)
    .accessibilityIdentifier("pano-complete")

    matcherNote(result.matcher)

    #if os(macOS)
      Button("Show in Finder") {
        NSWorkspace.shared.activateFileViewerSelecting([result.outputURL])
      }
      .accessibilityLabel("Reveal panorama output in Finder")
    #endif
  }

  private func previewImage(_ preview: PanoPreview) -> some View {
    let shown = preview.displayImage(autoCrop: session.options.autoCrop)
    return Image(decorative: shown, scale: 1)
      .resizable()
      .aspectRatio(contentMode: .fit)
      .frame(maxWidth: .infinity, maxHeight: maxImageHeight)
      .clipShape(RoundedRectangle(cornerRadius: MapleTokens.Radius.sm))
      .opacity(session.isPreviewing ? 0.45 : 1)
      .animation(.easeInOut(duration: 0.2), value: session.isPreviewing)
      .accessibilityElement()
      .accessibilityAddTraits(.isImage)
      .accessibilityLabel(
        session.isPreviewing
          ? "Previous panorama preview, updating"
          : "Panorama preview, \(shown.width) by \(shown.height) pixels")
  }

  private func stitchStatus(_ progress: PanoStitchProgress) -> some View {
    let percent = Int((progress.fraction * 100).rounded())
    return VStack(alignment: .leading, spacing: 8) {
      HStack {
        Text(progress.title)
          .font(.subheadline)
        Spacer()
        Text("\(percent)%")
          .font(.caption)
          .foregroundStyle(.secondary)
          .monospacedDigit()
      }
      .accessibilityHidden(true)
      ProgressView(value: progress.fraction)
        .progressViewStyle(.linear)
        .accessibilityLabel("\(progress.title), overall panorama merge progress")
        .accessibilityValue("\(percent) percent")
    }
  }

  private var rawFramesNote: some View {
    HStack(alignment: .top, spacing: 10) {
      MuiIcon(name: "info", size: .sm)
        .accessibilityHidden(true)
      VStack(alignment: .leading, spacing: 4) {
        Text("Panoramas need RAW photos")
          .font(.subheadline.weight(.medium))
        Text("JPEG, HEIC and other finished images can’t be merged. Select only RAW photos.")
          .font(.caption)
          .foregroundStyle(.secondary)
      }
    }
    .padding(.vertical, 4)
    .accessibilityElement(children: .combine)
    .accessibilityIdentifier("pano-needs-raw")
  }

  @ViewBuilder
  private var status: some View {
    switch session.previewState {
    case .idle:
      EmptyView()
    case .scheduled:
      HStack(spacing: 8) {
        ProgressView().controlSize(.small)
        Text(session.previewIsEdgesOnly ? "Updating edges…" : "Updating preview…")
          .font(.subheadline)
      }
      .accessibilityElement(children: .ignore)
      .accessibilityLabel(
        session.previewIsEdgesOnly
          ? "Panorama edges update scheduled" : "Panorama preview update scheduled")
    case .running(let stage, let overall):
      if session.previewIsEdgesOnly {
        edgesProgress(overall: overall)
      } else {
        progress(stage: stage, overall: overall)
      }
    case .ready:
      EmptyView()
    case .failed(let error):
      failure(error)
    }
  }

  private func edgesProgress(overall: Double) -> some View {
    HStack(spacing: 8) {
      ProgressView().controlSize(.small)
      Text("Updating edges…").font(.subheadline)
    }
    .padding(.vertical, 4)
    .accessibilityElement(children: .ignore)
    .accessibilityLabel("Updating panorama edges")
  }

  private func progress(stage: PanoStage, overall: Double) -> some View {
    let percent = Int((overall * 100).rounded())
    return VStack(alignment: .leading, spacing: 8) {
      HStack {
        Text("Building preview — \(stage.displayName)")
          .font(.subheadline)
        Spacer()
        Text("\(percent)%")
          .font(.caption)
          .foregroundStyle(.secondary)
          .monospacedDigit()
      }
      ProgressView(value: overall)
        .progressViewStyle(.linear)
      Text(
        "Matching a large set can take a few minutes. You can change options or create the panorama at any time."
      )
      .font(.caption)
      .foregroundStyle(.secondary)
    }
    .padding(.vertical, 4)
    .accessibilityElement(children: .ignore)
    .accessibilityLabel("Building panorama preview, \(stage.displayName), \(percent) percent")
  }

  @ViewBuilder
  private func mergeFailure(_ error: PanoMergeSession.StitchError) -> some View {
    failureMessage("Merge failed", error)
      .accessibilityLabel("Panorama merge failed: \(error.message)")

    Button("Try Again", action: onTryAgain)
      .accessibilityLabel("Retry the panorama merge with the same settings")
  }

  @ViewBuilder
  private func failure(_ error: PanoMergeSession.StitchError) -> some View {
    failureMessage("Preview failed", error)
      .accessibilityLabel("Panorama preview failed: \(error.message)")

    Button("Retry Preview", action: onRetry)
      .disabled(session.isRunning)
      .accessibilityLabel("Build the panorama preview again")
  }

  private func failureMessage(
    _ title: String, _ error: PanoMergeSession.StitchError
  ) -> some View {
    HStack(alignment: .top, spacing: 10) {
      MuiIcon(name: "warning", size: .sm, filled: true)
        .foregroundStyle(.red)
        .imageScale(.large)
        .accessibilityHidden(true)
      VStack(alignment: .leading, spacing: 4) {
        Text(title)
          .font(.subheadline.weight(.medium))
        Text(error.message)
          .font(.caption)
          .foregroundStyle(.secondary)
      }
    }
    .padding(.vertical, 4)
    .accessibilityElement(children: .combine)
  }
}
