// EditorClose.swift — one editor screen's way back to Preview, which takes a moment.

import Observation

/// Closing an editor waits for the picture on its canvas (`handOffDevelopedCanvas`). Meanwhile
/// the screen can go away on its own, or show another photo, and the host can open an editor
/// again. So a close ends only the screen that started it: one that is dropped never finishes.
@MainActor @Observable
public final class EditorClose {
  public private(set) var isUnderWay = false
  @ObservationIgnored private var latest = 0

  public init() {}

  /// `finish` follows `handOff`. A second call meanwhile does nothing.
  public func start(
    after handOff: @escaping @MainActor () async -> Void,
    then finish: @escaping @MainActor () -> Void
  ) {
    guard !isUnderWay else { return }
    isUnderWay = true
    latest += 1
    let started = latest
    Task {
      await handOff()
      guard isUnderWay, latest == started else { return }
      isUnderWay = false
      finish()
    }
  }

  /// The screen went away, or shows another photo. The next close starts afresh.
  public func drop() {
    if isUnderWay { isUnderWay = false }
  }
}
