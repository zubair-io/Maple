import Foundation

/// What one display-tier preview request produced (#5432), so a Preview page
/// can tell "retry later" from "stop asking".
public enum PreviewFetchOutcome: Sendable, Equatable {
  case data(Data)
  /// Nothing will ever be served for this asset; retrying cannot help.
  case notFound(reason: String)
  /// A read that failed for a reason that can pass, such as a dropped share.
  case transientFailure(reason: String)

  public var data: Data? {
    if case .data(let bytes) = self { return bytes }
    return nil
  }

  public var isRetryable: Bool {
    if case .transientFailure = self { return true }
    return false
  }

  /// An error domain and code, never a path: it can name private folders.
  public var reason: String? {
    switch self {
    case .data: return nil
    case .notFound(let reason), .transientFailure(let reason): return reason
    }
  }

  public static func classify(error: Error) -> PreviewFetchOutcome {
    if error is CancellationError { return .transientFailure(reason: "cancelled") }
    let nsError = error as NSError
    return .transientFailure(reason: "\(nsError.domain) \(nsError.code)")
  }
}
