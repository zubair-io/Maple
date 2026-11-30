import Foundation

// MARK: - ImageSourceBox

/// Sendable wrapper for an `(any ImageSource)?` value so it can be stored in
/// a `Sendable` enum without triggering Swift 6 isolation errors. The box
/// does NOT participate in equality or hashing (the surrounding PhotoGridItem
/// hashes on `id` only).
public struct ImageSourceBox: @unchecked Sendable {
    public let source: (any ImageSource)?

    public init(_ source: (any ImageSource)?) {
        self.source = source
    }
}

// MARK: - ThumbnailSource

/// Which backend loads the thumbnail for a grid item.
public enum ThumbnailSource: Sendable {
    /// Local filesystem or source-backed asset — routes through `ThumbnailLoader.shared`.
    case local(AssetRef, source: ImageSourceBox?)
    /// PhotoKit asset — routes through `PHImageManager` fast path.
    case photoKit(localID: String)
}

// MARK: - ThumbnailSource.Backend (pure routing helper)

extension ThumbnailSource {
    /// Pure enum describing which concrete backend will serve a thumbnail.
    /// Used by `ThumbnailProvider` and unit tests — the actual I/O lives in
    /// the provider; this helper is testable without Photos or network.
    public enum Backend: Sendable, Equatable {
        case thumbnailLoader(AssetRef, source: ImageSourceBox?)
        case photoKit(localID: String)

        public static func == (lhs: Backend, rhs: Backend) -> Bool {
            switch (lhs, rhs) {
            case (.thumbnailLoader(let la, _), .thumbnailLoader(let ra, _)):
                return la == ra
            case (.photoKit(let lid), .photoKit(let rid)):
                return lid == rid
            default:
                return false
            }
        }
    }

    /// Resolve a `ThumbnailSource` to the concrete backend that will serve it.
    /// This is the pure routing logic extracted from `ThumbnailProvider` so it
    /// can be unit-tested without any I/O.
    public func resolvedBackend() -> Backend {
        switch self {
        case .local(let ref, let box):
            return .thumbnailLoader(ref, source: box)
        case .photoKit(let localID):
            return .photoKit(localID: localID)
        }
    }
}
