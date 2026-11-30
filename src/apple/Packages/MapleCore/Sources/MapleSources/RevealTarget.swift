// RevealTarget.swift — where "reveal containing folder" should navigate for
// an asset (#2518). Pure derivation off `AssetRef` so the app-side action is
// a thin switch and the routing logic is unit-testable without SwiftUI.

import Foundation

/// The browse destination that contains an asset.
public enum RevealTarget: Equatable, Sendable {
    /// A local filesystem asset — open its parent directory in browse.
    case local(parent: URL)
    /// No revealable folder (e.g. a PhotoKit asset — no folder concept).
    case none
}

extension AssetRef {
    /// The containing-folder destination for this asset: the parent of
    /// `primaryURL` for local assets, `.none` otherwise (the info pane then
    /// shows a non-clickable path, or no path).
    public var revealTarget: RevealTarget {
        primaryURL.map { .local(parent: $0.deletingLastPathComponent()) } ?? .none
    }

    /// Containing folder for the info pane's clickable row — what the reveal
    /// action opens. `nil` for assets without a local file.
    public var displayFolder: String? {
        primaryURL?.deletingLastPathComponent().path
    }
}
