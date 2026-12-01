// AppShell+Panorama.swift — opening, finishing and dismissing the panorama
// merge view (#1236), and keeping it from being swiped away mid-flow (#5662).

import MapleCore
import MapleLibraryUI
import SwiftUI

@MainActor
extension AppShell {
  // MARK: - Panorama merge actions (M2, #1236)

  /// Open the panorama merge view with the currently-selected assets.
  /// Only called when `browseVM.canMergePanorama` is true.
  func openPanoramaMerge() {
    guard browseVM.canMergePanorama else { return }
    panoMergeSession.reset()
    mode = .panoramaMerge
  }

  func completePanoramaMerge(_ result: PanoResult) {
    browseVM.injectPanoResult(url: result.outputURL)
  }

  /// Dismiss the panorama merge view and return to browse. Exits select
  /// mode so the grid resets to normal tap-to-open behaviour.
  ///
  /// Always cancels the in-flight stitch, so none leaks after the view is
  /// gone. The view only reaches here after the user confirmed discarding a
  /// running or finished stitch (#5662), and iPhone and iPad present it as a
  /// cover no swipe can close.
  func dismissPanoramaMerge() {
    releasePanoramaMerge()
    mode = .browse
    browseVM.exitSelectMode()
  }

  /// Also runs when something else (a deep link, reveal) moves `mode` away
  /// while the view is up, so a stitch is never left running with no UI.
  func releasePanoramaMerge() {
    panoMergeSession.cancel()
  }

  var panoMergeIsPresented: Binding<Bool> {
    Binding(
      get: { mode == .panoramaMerge },
      set: { if !$0 { dismissPanoramaMerge() } }
    )
  }

  var panoMergeView: some View {
    PanoMergeView(
      assets: browseVM.selectedAssets(sessions: sessions),
      source: browseVM.currentSource,
      session: panoMergeSession,
      onDismiss: { dismissPanoramaMerge() },
      onComplete: { result in completePanoramaMerge(result) },
      onOpenPanoSettings: {
        dismissPanoramaMerge()
        showAppSettings(initialTab: .pano)
      }
    )
  }
}

extension View {
  func panoMergePresentation<Content: View>(
    isPresented: Binding<Bool>, @ViewBuilder content: @escaping () -> Content
  ) -> some View {
    #if os(iOS)
      fullScreenCover(isPresented: isPresented, content: content)
    #else
      sheet(isPresented: isPresented) {
        content().frame(minWidth: 560, minHeight: 480)
      }
    #endif
  }
}
