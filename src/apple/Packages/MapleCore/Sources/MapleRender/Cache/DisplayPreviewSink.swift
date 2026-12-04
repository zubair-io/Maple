// DisplayPreviewSink.swift — where the editor persists a developed display
// preview (#2009).
//
// The editor renders to screen per slider tick but persists the AVIF preview
// only on an idle debounce + on exit (see `EditSession+DisplayPreviewPersist`).
// A local file asset writes the bytes next to the RAW, at
// `MapleSidecarPaths.previewURL` (`LocalDisplayPreviewSink`), the same way
// its XMP sidecar is saved. Sinks take fully-encoded AVIF bytes (the encode
// is `ThumbnailLoader.encodeDisplayPreview`). Failures are swallowed: a
// preview is a pure cache, so a failed write just leaves the tier to be
// regenerated on the next read.

import Foundation

/// A destination for a developed display-preview AVIF. `Sendable` so the
/// persister can hand it to a detached encode/upload task.
public protocol DisplayPreviewSink: Sendable {
  /// Persist the already-encoded AVIF `bytes` as this asset's canonical
  /// `<filename>.avif` preview. Best-effort — never throws (a preview is a
  /// pure cache).
  ///
  /// For an asset without a file URL, leaving the editor after a write asks
  /// the source for the photo's thumbnail again, once (#6392). Return only
  /// when that request would get the new thumbnail. Otherwise the source has
  /// to report a new `thumbnailChangeToken(for:)` once the new thumbnail is
  /// ready, and the edit shows the next time the tile loads. Give the same
  /// photo the same `thumbnailProvenance` on every route that lists it
  /// (folder, timeline, search), or the refresh will miss tiles on the other routes.
  func write(_ bytes: Data) async
}

/// Writes the developed preview to `MapleSidecarPaths.previewURL` next to a
/// local RAW — the on-disk sibling of how `XMPSidecarStore` writes the `.xmp`.
public struct LocalDisplayPreviewSink: DisplayPreviewSink {
  let previewURL: URL
  let assetURL: URL?
  let scopeParentURL: URL?
  let sidecarStore: XMPSidecarStore?

  public init(
    previewURL: URL, assetURL: URL? = nil, scopeParentURL: URL? = nil,
    sidecarStore: XMPSidecarStore? = nil
  ) {
    self.previewURL = previewURL
    self.assetURL = assetURL
    self.scopeParentURL = scopeParentURL
    self.sidecarStore = sidecarStore
  }

  public func write(_ bytes: Data) async {
    if let sidecarStore {
      try? await sidecarStore.writeDerivativeIfCurrent { writeLocally(bytes) }
    } else {
      writeLocally(bytes)
    }
  }

  /// Keep scope acquisition, filesystem I/O and release in one synchronous operation.
  private func writeLocally(_ bytes: Data) {
    let accessing = scopeParentURL?.startAccessingSecurityScopedResource() ?? false
    defer { if accessing { scopeParentURL?.stopAccessingSecurityScopedResource() } }
    DisplayPreviewStore.shared.storeEditorPreview(bytes, previewURL: previewURL, assetURL: assetURL)
  }
}
