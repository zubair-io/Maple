// PhotoGridItem.swift — unified value model for every photo-grid surface.
//
// Part of the grid-unify refactor (#1490 M0). Five new shared components
// replace four near-duplicate grid/cell implementations. Each surface maps
// its DTO → PhotoGridItem; PhotoThumbnailCell renders it via ThumbnailProvider.
//
// Design: docs/superpowers/specs/2026-06-24-unify-photo-grids-design.md
//
// Note on Hashable: ThumbnailSource intentionally does NOT conform to Hashable
// because the `.local` case carries `(any ImageSource)?` — an existential
// backed by an actor protocol — which is not Hashable. PhotoGridItem equality
// compares `id` + `overlays` so SwiftUI re-renders a cell when its badges change
// (rating/flag) under a stable id; `hash(into:)` stays `id`-only (a same-id,
// different-overlays hash collision is permitted by the Hashable contract).

import Foundation

// MARK: - OverlayStyle

/// Controls which badge layout variant `GridCellOverlayView` renders.
///
/// - `.phone`   — S2 phone spec: green pick dot top-left, ≥4★ gold bottom-left.
/// - `.desktop` — iPad/Mac chrome: the Transit flag, star and rating mark bottom-leading.
public enum OverlayStyle: Sendable, Hashable {
    case phone
    case desktop
}

// MARK: - GridCellBadge

/// One badge a host puts on a grid tile for a state of its own (kept on the
/// server only, waiting to upload). Maple draws the icon and speaks the label.
public struct GridCellBadge: Sendable, Hashable {
    /// An icon name from the Maple UI icon registry.
    public var icon: String
    public var accessibilityLabel: String

    public init(icon: String, accessibilityLabel: String) {
        self.icon = icon
        self.accessibilityLabel = accessibilityLabel
    }
}

// MARK: - GridCellOverlays

/// All the badge/state data a `PhotoThumbnailCell` needs to render its overlay
/// layer. Separated from `ThumbnailSource` so the cell can be driven purely
/// from value data without knowing about the load backend.
public struct GridCellOverlays: Sendable, Hashable {
    /// Star rating 0..5. `0` means unrated.
    public var rating: Int = 0
    /// Pick / reject flag. `nil` means no flag (same as `.none` on `CullFlag`).
    public var flag: CullFlag? = nil
    /// True when the asset is a video — reserved for a video-indicator badge.
    public var isVideo: Bool = false
    /// Phone vs. desktop badge layout.
    public var style: OverlayStyle = .phone
    /// True when `CullingState.hidden == true` — dims the thumbnail and shows
    /// the "HIDDEN" badge (see `PhotoThumbnailCell`).
    public var hidden: Bool = false
    /// Which half of a Live Photo pair this tile is, or `nil` for any other asset.
    public var livePhoto: LivePhotoLink.Role? = nil
    /// The host's own badge, or `nil` for none.
    public var badge: GridCellBadge? = nil
    /// True once the photo has a sidecar.
    public var edited: Bool = false

    public init(
        rating: Int = 0,
        flag: CullFlag? = nil,
        isVideo: Bool = false,
        style: OverlayStyle = .phone,
        hidden: Bool = false,
        livePhoto: LivePhotoLink.Role? = nil,
        badge: GridCellBadge? = nil,
        edited: Bool = false
    ) {
        self.rating = rating
        self.flag = flag
        self.isVideo = isVideo
        self.style = style
        self.hidden = hidden
        self.livePhoto = livePhoto
        self.badge = badge
        self.edited = edited
    }
}

// MARK: - PhotoGridItem

/// Unified grid item. Every surface converts its DTO to a `PhotoGridItem`;
/// `PhotoThumbnailCell` and `ThumbnailProvider` only know this type.
///
/// `id` is the stable grid identity used as the SwiftUI `.task(id:)` token,
/// the selection key, and the zoom-transition tag (`matchedTransitionSource`).
/// `displayName` is the human-readable asset name used for the per-cell
/// accessibility identifier (`"thumb-<displayName>"`) that the UITest harness
/// resolves — e.g. `app.buttons["thumb-test_0017"]`. LibraryCell carried
/// this as `asset.displayName`; the shared cell restores it via this field.
public struct PhotoGridItem: Identifiable, Sendable {
    public let id: String
    /// Human-readable name used for `.accessibilityIdentifier("thumb-\(displayName)")`.
    public let displayName: String
    public let thumbnailSource: ThumbnailSource
    public var overlays: GridCellOverlays

    public init(
        id: String,
        displayName: String,
        thumbnailSource: ThumbnailSource,
        overlays: GridCellOverlays = .init()
    ) {
        self.id = id
        self.displayName = displayName
        self.thumbnailSource = thumbnailSource
        self.overlays = overlays
    }
}

// MARK: - Hashable conformance (id-based)

extension PhotoGridItem: Hashable {
    public static func == (lhs: PhotoGridItem, rhs: PhotoGridItem) -> Bool {
        lhs.id == rhs.id && lhs.overlays == rhs.overlays
    }

    public func hash(into hasher: inout Hasher) {
        hasher.combine(id)
    }
}

// MARK: - Accessibility

extension PhotoGridItem {
    /// What a tile is spoken as: its name, then each state its badges show,
    /// then whether it is selected while a multi-selection is open. The cell
    /// is one accessibility element, so a badge is heard only through this.
    public func accessibilityLabel(multiSelectChecked: Bool?) -> String {
        [
            displayName,
            overlays.livePhoto == nil ? nil : "Live Photo",
            overlays.flag == .pick ? "picked" : overlays.flag == .reject ? "rejected" : nil,
            overlays.rating > 0 ? "\(overlays.rating) \(overlays.rating == 1 ? "star" : "stars")" : nil,
            overlays.edited ? "edited" : nil,
            overlays.badge?.accessibilityLabel,
            multiSelectChecked.map { $0 ? "selected" : "not selected" },
        ]
        .compactMap { $0 }
        .joined(separator: ", ")
    }
}

// MARK: - Per-surface adapters

extension PhotoGridItem {

    // MARK: Local asset adapter

    /// Maps a local `AssetRef` to a `PhotoGridItem`. Uses `stableID` as the
    /// grid identity (falls back to UUID string when stableID is nil — those
    /// items won't match across grid reloads, which is acceptable for url-less
    /// sourceless refs where no stable cross-session id is available).
    ///
    /// - Parameters:
    ///   - asset: The local asset reference.
    ///   - source: The image source the asset came from (PhotoKit, SMB, …).
    ///   - overlays: Pre-built overlay state (rating, flag, style).
    public init(local asset: AssetRef, source: (any ImageSource)?, overlays: GridCellOverlays) {
        let stableID = asset.stableID ?? asset.id.uuidString
        self.init(
            id: stableID,
            displayName: asset.displayName,
            thumbnailSource: .local(asset, source: ImageSourceBox(source)),
            overlays: overlays
        )
    }

}
