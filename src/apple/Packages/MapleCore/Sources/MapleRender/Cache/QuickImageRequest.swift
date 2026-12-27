// QuickImageRequest.swift — one image request to a library that may answer
// first with a small stand-in, then with the full image, or never (#6860).

import Foundation
import os

public enum QuickImageRequest {
  public enum Event<Image: Sendable>: Sendable {
    /// Good enough to show while the full image is fetched.
    case standIn(Image)
    /// The fetch is moving, such as a download.
    case progress
    /// The last answer; nil when there is no image.
    case final(Image?)
  }

  /// The full image, after passing any stand-in to `showStandIn`. Nil when
  /// the request ends without one, when nothing at all happens for
  /// `patience`, or when cancelled; `begin` returns what stops the request.
  public static func run<Image: Sendable>(
    patience: Duration,
    begin:
      @escaping @Sendable (@escaping @Sendable (Event<Image>) -> Void) ->
      (@Sendable () -> Void),
    showStandIn: (Image) async -> Void
  ) async -> Image? {
    let (events, continuation) = AsyncStream<Event<Image>>.makeStream()
    let lastEvent = OSAllocatedUnfairLock(initialState: ContinuousClock.now)
    let watchdog = Task {
      while !Task.isCancelled {
        let deadline = lastEvent.withLock { $0 } + patience
        guard ContinuousClock.now < deadline else { return continuation.finish() }
        try? await Task.sleep(until: deadline)
      }
    }
    let stop = try? await BlockingWork.run {
      begin { event in
        lastEvent.withLock { $0 = .now }
        continuation.yield(event)
        if case .final = event { continuation.finish() }
      }
    }
    defer {
      watchdog.cancel()
      stop?()
    }
    guard stop != nil else { return nil }
    for await event in events {
      switch event {
      case .standIn(let image): await showStandIn(image)
      case .progress: break
      case .final(let image): return image
      }
    }
    return nil
  }
}
