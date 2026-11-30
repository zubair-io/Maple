import Foundation

extension ThumbnailSource {
  /// Whether the display tier is one fixed size whatever `maxDimension` a
  /// caller asks for (#5432). Only PhotoKit renders to the requested size;
  /// the local `.maple/previews` tier and `ImageSource.preview(for:)` are a
  /// single 1280 px artifact. Re-requesting a fixed tier for "more pixels"
  /// reads the same bytes again.
  public var hasFixedPreviewTier: Bool {
    if case .photoKit = resolvedBackend() { return false }
    return true
  }

  /// The backend's name in `PreviewLoadLog` lines.
  public var previewLogKind: String {
    switch resolvedBackend() {
    case .thumbnailLoader(let ref, let box):
      if ref.primaryURL != nil { return "local" }
      return box?.source == nil ? "sourceless" : "source"
    case .photoKit: return "photokit"
    }
  }
}
