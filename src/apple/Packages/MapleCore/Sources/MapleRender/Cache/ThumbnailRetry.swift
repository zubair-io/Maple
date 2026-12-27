// ThumbnailRetry.swift — how a visible cell recovers from an empty
// thumbnail (#5735).
//
// Grid and filmstrip cells load inside their own `.task`, which SwiftUI
// cancels when the cell leaves the screen. The retry runs inside that same
// task, so it costs nothing per scroll frame and stops the moment the cell
// disappears.

import Foundation

public enum ThumbnailRetry {
  /// Waits before each retry of an empty thumbnail: two more attempts over
  /// about 8 seconds, then further and further apart for as long as the cell
  /// stays on screen, because an asset that cannot be rendered repeats its
  /// whole render (#6860).
  public static var delays: some Sequence<Duration> {
    repeatingLast(of: [.seconds(2), .seconds(6), .seconds(30), .seconds(60), .seconds(120)])
  }

  /// Whether a cell should look unavailable rather than loading after this
  /// many empty answers. It is still retried.
  public static func looksUnavailable(afterEmptyAnswers count: Int) -> Bool { count > 2 }

  /// Waits before each retry of a thumbnail a source answers over the
  /// network: a growing backoff, then every 30 seconds for as long as the
  /// cell stays on screen. A service that is starting up or busy can refuse
  /// a whole first screen for longer than `delays` lasts, and asking it
  /// again is one small request.
  public static var networkDelays: some Sequence<Duration> {
    repeatingLast(of: [.seconds(2), .seconds(6), .seconds(15), .seconds(30)])
  }

  private static func repeatingLast(of ramp: [Duration]) -> some Sequence<Duration> {
    (0...).lazy.map { ramp[min($0, ramp.count - 1)] }
  }

  /// The wait between two attempts, cut short when the app comes to the
  /// front or the network returns.
  public static func pause(for delay: Duration) async throws {
    try await RetryWake.shared.sleep(for: delay)
  }

  /// `networkDelays` for an asset with no file on this device whose source
  /// answers thumbnails over the network, `delays` otherwise. None for a kind
  /// of file that has no thumbnail, such as audio.
  public static func schedule(
    for asset: AssetRef, from source: (any ImageSource)?
  ) -> AnySequence<Duration> {
    if let url = asset.primaryURL, hasNoThumbnail(url) { return AnySequence([]) }
    return asset.primaryURL == nil && source?.thumbnailsWaitOnNetwork == true
      ? AnySequence(networkDelays) : AnySequence(delays)
  }

  static func hasNoThumbnail(_ url: URL) -> Bool {
    let ext = url.pathExtension.lowercased()
    return StubExtensions.all.contains(ext) || AudioExtensions.all.contains(ext)
  }

  public static func schedule(for source: ThumbnailSource) -> AnySequence<Duration> {
    switch source {
    case .local(let asset, let box): schedule(for: asset, from: box?.source)
    case .photoKit: AnySequence(delays)
    }
  }

  /// `attempt`'s result, retried after each delay while it comes back empty
  /// and the calling task has not been cancelled. `onEmpty` hears of each
  /// empty answer with the number of them so far.
  public static func load<Value>(
    isolation: isolated (any Actor)? = #isolation,
    delays: some Sequence<Duration> = delays,
    sleep: (Duration) async throws -> Void = { try await pause(for: $0) },
    onEmpty: (Int) async -> Void = { _ in },
    _ attempt: () async -> Value?
  ) async -> Value? {
    if let value = await attempt() { return value }
    var empty = 0
    for delay in delays {
      empty += 1
      guard !Task.isCancelled else { return nil }
      await onEmpty(empty)
      do { try await sleep(delay) } catch { return nil }
      guard !Task.isCancelled else { return nil }
      if let value = await attempt() { return value }
    }
    return nil
  }
}
