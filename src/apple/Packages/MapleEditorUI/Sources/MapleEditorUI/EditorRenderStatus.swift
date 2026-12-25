// Frame publication and decode progress invalidate this leaf, not editor chrome.
import MapleRender
import MapleCanvasUI
import MapleTheme
import SwiftUI

public struct EditorRenderStatus: View {
  let session: EditSession

  public init(session: EditSession) {
    self.session = session
  }

  public var body: some View {
    ZStack {
      if let denoise = session.deepDenoiseProgress.progress {
        VStack(spacing: 8) {
          ProgressView(value: denoise.fraction)
            .progressViewStyle(.linear)
            .frame(maxWidth: 240)
            .accessibilityIdentifier("editor-deep-denoise-progress")
            .accessibilityValue(Text("\(Int(denoise.fraction * 100)) percent"))
          Text("Deep denoise — pass \(denoise.pass) of 2")
            .font(.caption)
            .foregroundStyle(MapleTokens.textMuted)
        }
        .padding(20)
        .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 14))
      }
    }
    .allowsHitTesting(false)
  }
}

/// Isolates first-frame observations from the rest of the editor header.
public struct EditorHistogramChip: View {
  let session: EditSession

  public init(session: EditSession) {
    self.session = session
  }

  public var body: some View {
    ZStack {
      if Self.isLoading(session) {
        IndeterminateLoadingBar()
          .padding(.horizontal, 8)
      } else {
        MiniHistogram(session: session)
      }
    }
    .frame(maxWidth: 140)
    .frame(height: 26)
    .padding(.horizontal, 12)
    .allowsHitTesting(false)
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("editor-pill-histogram")
  }

  /// True until the photo's first frame, while the chip shows progress.
  static func isLoading(_ session: EditSession) -> Bool {
    let gpuActive = FullImageViewVM.shouldPresentViaGpuCanvas(
      flagEnabled: GpuLiveFlag.isEnabled,
      isRaw: session.asset.isRaw,
      showingOriginal: session.showingOriginal,
      presentFailed: session.gpuPresentFailed
    )
    return EditSession.shouldShowLoadingIndicator(
      isResolvingFirstFrame: session.isResolvingFirstFrame,
      isRendering: session.isRendering,
      hasOnscreenFrame: EditSession.canvasHasFrame(
        gpuActive: gpuActive,
        gpuFramePresented: session.gpuFramePresented,
        hasRenderedPreview: session.renderedPreview != nil,
        renderedPreviewIsFullRender: session.renderedPreviewIsFullRender
      )
    )
  }
}

public struct EditorFrameTimeHUD: View {
  let session: EditSession

  public init(session: EditSession) {
    self.session = session
  }

  public var body: some View {
    if GpuLiveFlag.isEnabled, GpuHudFlag.isEnabled,
      let stats = session.gpuLiveDriver?.frameStats
    {
      GpuFrameTimeHud(stats: stats)
    }
  }
}
