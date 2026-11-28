import CoreGraphics
import Observation

/// A local tile draws its bitmap only once it is verified for the current reload
/// key, so it never shows an old edit (#5346); the bitmap itself is kept so a
/// re-check of the same revision skips the decode. Cloud and PhotoKit tiles have
/// no source stamp and draw whatever they hold.
@MainActor @Observable
public final class TileBitmapDisplay {
  public enum Outcome: Equatable {
    case reused, adopted, loaded, failed, cancelled
  }

  private var image: CGImage?
  private var revision: String?
  private var verifiedReloadKey: String?
  @ObservationIgnored private var loadingReloadKey: String?

  public init() {}

  public func visibleImage(reloadKey: String, isLocalSource: Bool) -> CGImage? {
    guard isLocalSource else { return image }
    return verifiedReloadKey == reloadKey ? image : nil
  }

  public func disappear() {
    verifiedReloadKey = nil
  }

  public func showFinal(_ final: CGImage, revision key: String) {
    image = final
    revision = key
  }

  /// A local tile's `resolveKey` stamps its source.
  public func reload(
    reloadKey: String,
    isLocalSource: Bool,
    resolveKey: () async -> String,
    onResolved: (String) -> Void,
    cachedImage: (String) -> CGImage?,
    load: (String, @escaping @MainActor (CGImage) -> Void) async -> CGImage?
  ) async -> Outcome {
    loadingReloadKey = reloadKey
    if isLocalSource { verifiedReloadKey = nil }
    let key = await resolveKey()
    guard !Task.isCancelled else { return .cancelled }
    onResolved(key)
    if revision == key, image != nil {
      verifiedReloadKey = reloadKey
      return .reused
    }
    if let cached = cachedImage(key) {
      set(cached, revision: key)
      return .adopted
    }
    set(cachedImage("camera:" + key), revision: nil)
    let final = await load(key) { [weak self] camera in
      guard !Task.isCancelled else { return }
      self?.set(camera, revision: nil)
    }
    guard !Task.isCancelled else { return .cancelled }
    guard let final else { return .failed }
    set(final, revision: key)
    return .loaded
  }

  private func set(_ new: CGImage?, revision newRevision: String?) {
    image = new
    revision = newRevision
    verifiedReloadKey = loadingReloadKey
  }
}
