// PictureDecoding.swift — where stored pictures are decoded (#6860).
//
// ImageIO's AVIF decoder hands parts of a picture to helper threads and waits
// for them. On Swift's shared threads, one per core, enough decodes at once
// leave no thread for the helpers: all of them wait forever, and so does every
// other load in the app. Decodes therefore run on Dispatch threads, a few at a
// time, and one that hangs gives its place back.

import Foundation

public enum PictureDecoding {
  private static let places = BoundedAsyncSemaphore(
    value: max(2, min(4, ProcessInfo.processInfo.activeProcessorCount / 2)))

  /// Runs `decode` and suspends the caller until it returns. Throws only when
  /// the caller is cancelled first, or what `decode` throws.
  public static func run<T: Sendable>(
    _ decode: @escaping @Sendable () throws -> T
  ) async throws -> T {
    let place = try await places.lease(limit: .seconds(8))
    do {
      let decoded = try await BlockingWork.run(decode)
      await place.end()
      return decoded
    } catch {
      await place.end()
      throw error
    }
  }
}
