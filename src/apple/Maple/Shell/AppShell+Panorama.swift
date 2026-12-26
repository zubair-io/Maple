// AppShell+Panorama.swift — opening, finishing and dismissing the panorama
// merge view (#1236), and keeping it from being swiped away mid-flow (#5662).

import MapleCore
import MapleLibraryUI
import SwiftUI

/// Panoramas to stitch one after another, each opened when the one before it
/// was finished and closed.
struct PanoMergeQueue: Equatable {
  private(set) var waiting: [[AssetRef]] = []
  private(set) var isFirstDone = false

  init(_ panoramas: [[AssetRef]] = []) { waiting = panoramas }

  var current: [AssetRef]? { waiting.first }

  mutating func finishFirst() { isFirstDone = true }

  /// Moves on once the first is closed. Closing it unfinished gives up the
  /// rest. Returns whether there is another to open.
  mutating func closeFirst() -> Bool {
    waiting = isFirstDone ? Array(waiting.dropFirst()) : []
    isFirstDone = false
    return !waiting.isEmpty
  }
}

@MainActor
extension AppShell {
  // MARK: - Panorama merge actions (M2, #1236)

  /// Open the panorama merge view with the currently-selected assets.
  /// Only called when `browseVM.canMergePanorama` is true.
  func openPanoramaMerge() {
    guard browseVM.canMergePanorama else { return }
    openPanoramaMerge(PanoMergeQueue())
  }

  /// Opens each of `queue`'s panoramas in turn; an empty one opens the grid's
  /// selection.
  func openPanoramaMerge(_ queue: PanoMergeQueue) {
    panoMergeQueue = queue
    panoMergeSession.reset()
    mode = .panoramaMerge
  }

  func completePanoramaMerge(_ result: PanoResult) {
    guard panoMergeQueue.current != nil else {
      return browseVM.injectPanoResult(url: result.outputURL)
    }
    panoMergeQueue.finishFirst()
    folderRefreshGeneration += 1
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
    if panoMergeQueue.closeFirst() { return panoMergeSession.reset() }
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
      assets: panoMergeQueue.current ?? browseVM.selectedAssets(sessions: sessions),
      source: browseVM.currentSource,
      session: panoMergeSession,
      onDismiss: { dismissPanoramaMerge() },
      onComplete: { result in completePanoramaMerge(result) },
      onOpenPanoSettings: {
        panoMergeQueue = PanoMergeQueue()
        dismissPanoramaMerge()
        showAppSettings(initialTab: .pano)
      }
    )
    .id(panoMergeQueue.waiting.count)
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
