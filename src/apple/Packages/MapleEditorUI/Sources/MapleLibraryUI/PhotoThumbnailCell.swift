// PhotoThumbnailCell.swift — shared thumbnail cell for all photo-grid surfaces.
//
// Part of the grid-unify refactor (#1490 M0). Owns:
//   - load lifecycle (.task + cancel on disappear via task cancellation)
//   - overlay rendering (badges from GridCellOverlays, selection outline)
//   - tap routing (closure, same pattern as BrowseGrid)
//
// Overlay visuals are ported verbatim from the existing cells:
//   - phone pick-dot + ≥4★ gold   ← LibraryCell.phoneBadgeOverlay
//   - desktop rating/flag mark     ← the Transit tile mark (#6699)
//
// M1b additions (#1490):
//   - accessibilityIdentifier("thumb-\(item.displayName)") — restores the
//     UITest harness identifier that LibraryCell had (`asset.displayName`).
//   - multiSelectChecked — when non-nil, renders a top-trailing checkmark
//     badge (checked: white-on-accent; unchecked: white-on-scrim) and
//     suppresses the single-select outline. Matches BrowseGrid's original
//     multi-select chrome exactly.

import MapleCanvasUI
import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

// MARK: - PhotoThumbnailCell

public struct PhotoThumbnailCell: View {

  // MARK: Inputs

  let item: PhotoGridItem
  let provider: ThumbnailProvider
  let displayMode: GridDisplayMode

  var isSelected: Bool = false
  /// Multi-select checked state. When non-nil the cell is in multi-select
  /// mode and renders a checkmark badge at top-trailing:
  ///   - `true`  — filled checkmark.circle.fill white-on-accent (selected)
  ///   - `false` — unfilled circle white-on-dark-scrim (unselected)
  /// Also suppresses the single-select outline so the two indicators don't
  /// conflict. When `nil` behaves as before (single-select outline only).
  var multiSelectChecked: Bool? = nil
  /// Drag-onto-source-tree payload (#2646). `nil` disables dragging for
  /// this cell entirely (the default — PhotoKit surfaces
  /// never opt in). When non-nil, carries either just this item's id or
  /// the whole active selection — the caller (`BrowseGrid`) decides,
  /// per the design doc's "multi-select drag carries the whole selection
  /// if the dragged item is part of it."
  var dragPayload: DraggedAssetPayload? = nil
  /// Cell tap handler. Receives the cell's frame in the window's
  /// coordinate space at the moment of the tap — the iPhone Preview hero
  /// grows out of exactly that rect. `nil` makes a display-only tile: no
  /// gesture, no button trait, no VoiceOver action.
  var onTap: ((CGRect) -> Void)? = nil
  /// Publishes this cell's live frame in the window's coordinate space on
  /// every layout change. The iPhone grid attaches it to the SELECTED cell
  /// only — one geometry watcher, not one per tile — so the Preview hero
  /// knows where to grow from and where to land.
  var onFrameChange: ((CGRect) -> Void)? = nil
  /// Fired from the cell's `.onAppear`. SwiftUI may call `.onAppear` more than
  /// once (re-insertion / scroll in-out), so the work MUST be idempotent — use
  /// it for session priming or page-load triggers, not exactly-once side effects.
  /// The thumbnail `.task(id:)` runs independently; this is a supplemental hook.
  var onAppear: (() -> Void)? = nil
  var onLoad: (() async -> Void)? = nil
  /// Right-click / long-press context menu content (#2653 — grid "Move to
  /// Trash"). `nil` disables the context menu entirely for this cell (the
  /// default — PhotoKit surfaces don't opt in).
  var contextMenuItems: AnyView? = nil
  /// Width over height of the thumbnail.
  var aspect: CGFloat = 1
  var cornerRadius: CGFloat = ThumbnailImage.cornerRadius

  public init(
    item: PhotoGridItem,
    provider: ThumbnailProvider,
    displayMode: GridDisplayMode,
    isSelected: Bool = false,
    multiSelectChecked: Bool? = nil,
    dragPayload: DraggedAssetPayload? = nil,
    onTap: ((CGRect) -> Void)? = nil,
    onFrameChange: ((CGRect) -> Void)? = nil,
    onAppear: (() -> Void)? = nil,
    onLoad: (() async -> Void)? = nil,
    contextMenuItems: AnyView? = nil,
    aspect: CGFloat = 1,
    cornerRadius: CGFloat = ThumbnailImage.cornerRadius
  ) {
    self.item = item
    self.provider = provider
    self.displayMode = displayMode
    self.isSelected = isSelected
    self.multiSelectChecked = multiSelectChecked
    self.dragPayload = dragPayload
    self.onTap = onTap
    self.onFrameChange = onFrameChange
    self.onAppear = onAppear
    self.onLoad = onLoad
    self.contextMenuItems = contextMenuItems
    self.aspect = aspect
    self.cornerRadius = cornerRadius
  }

  @Environment(\.browseStyle) private var style

  // MARK: State

  /// Decoded thumbnail bitmap. Fetched + decoded OFF the main actor in the
  /// `.task` below and cached by asset id + saved revision; never decoded in `body`.
  @State private var tile = TileBitmapDisplay()
  /// The reload key that has given no picture several times over.
  @State private var unavailableKey: String?
  private var isLocalSource: Bool { item.thumbnailSource.localAssetURL != nil }

  private var shownBitmap: CGImage? {
    tile.visibleImage(reloadKey: reloadKey, isLocalSource: isLocalSource)
  }

  private var reloadKey: String {
    DevelopedImageRevision.shared.reloadKey(
      for: item.id, source: item.thumbnailSource)
  }

  /// A local decoded bitmap needs a fresh source stamp before reuse.
  /// PhotoKit and SMB keys have no local filesystem metadata and remain safe to
  /// peek synchronously for an immediate scroll-back image.
  private var hotImage: CGImage? {
    guard item.thumbnailSource.localAssetURL == nil else { return nil }
    let key = DevelopedImageRevision.shared.decodedKey(for: item.id, source: item.thumbnailSource)
    return ThumbnailDecoder.cachedImage(forKey: key)
  }

  /// Multi-select-aware accessibility label — restores the per-cell
  /// "<name>, selected / not selected" announcement BrowseGrid had before the
  /// shared-cell migration. Single-select mode announces just the name.
  private var accessibilityLabelText: String {
    item.accessibilityLabel(multiSelectChecked: multiSelectChecked)
  }

  /// Selection hint, multi-select only. Empty (no hint) in single-select
  /// because the tap action is surface-specific (open vs. select), so only the
  /// universal multi-select select/deselect hint is asserted here.
  private var accessibilityHintText: String {
    guard let checked = multiSelectChecked else { return "" }
    return "Double tap to \(checked ? "deselect" : "select")"
  }

  /// A rejected photo goes quiet in the desktop grid, as in the design.
  private var isQuietReject: Bool {
    item.overlays.style == .desktop && item.overlays.flag == .reject
  }

  private var marksOnPhone: Bool { style == .phone && multiSelectChecked != nil }

  // MARK: Body

  public var body: some View {
    // The sync `cachedImage(forKey:)` peek shows sourceless assets at once.
    ThumbnailImage(
      image: shownBitmap ?? hotImage,
      isUnavailable: unavailableKey == reloadKey,
      displayMode: displayMode,
      aspect: aspect,
      cornerRadius: cornerRadius
    )
    .opacity(item.overlays.hidden ? 0.4 : (isQuietReject ? TransitTokens.ink4 : 1.0))
    .overlay {
      GridCellOverlayView(overlays: item.overlays)
    }
    .overlay(alignment: marksOnPhone ? .topTrailing : .topLeading) {
      GridCornerBadges(overlays: item.overlays)
    }
    .overlay {
      if marksOnPhone, let checked = multiSelectChecked { PhoneSelectMark(isChecked: checked) }
    }
    .overlay(alignment: .topTrailing) {
      // Multi-select badge — only present when multiSelectChecked is non-nil.
      if !marksOnPhone, let checked = multiSelectChecked {
        MuiIcon(
          name: checked ? "check_circle" : "radio_button_unchecked", size: .md, filled: checked
        )
        .font(.system(size: 20, weight: .semibold))
        .foregroundStyle(checked ? .white : Color.white.opacity(0.90))
        .background(
          Circle()
            .fill(checked ? MuiTokens.marker : Color.black.opacity(0.45))
            .padding(-2)
        )
        .padding(6)
        .accessibilityHidden(true)
      }
    }
    // Drag preview (#2779): the cell's already-decoded bitmap (or the
    // sync `cachedImage` peek used above for the tile itself) — no
    // new decode work for the preview closure. `nil` when neither is
    // available yet (fast drag on a just-scrolled-in cell); the
    // preview then falls back to `ThumbnailImage`'s placeholder.
    .modifier(
      DragPayloadModifier(
        id: item.id,
        payload: dragPayload,
        thumbnail: shownBitmap ?? hotImage)
    )
    .onAppear { onAppear?() }
    .modifier(OptionalContextMenu(items: contextMenuItems))
    // Accessibility: UITest harness resolves cells by displayName via
    // `app.buttons["thumb-<displayName>"]` — mirrors LibraryCell's
    // `.accessibilityIdentifier("thumb-\(asset.displayName)")`.
    .accessibilityElement(children: .ignore)
    .accessibilityAddTraits(onTap == nil ? [] : .isButton)
    .accessibilityIdentifier("thumb-\(item.displayName)")
    .accessibilityLabel(accessibilityLabelText)
    .accessibilityHint(accessibilityHintText)
    // Attach activation after the final accessibility element: ignoring the
    // thumbnail's children must not discard its VoiceOver press action.
    .modifier(OptionalTapWithFrame(onTap: onTap, onFrameChange: onFrameChange))
    .task(id: item.id) { await onLoad?() }
    .task(id: reloadKey) {
      let outcome = await tile.reload(
        reloadKey: reloadKey,
        isLocalSource: isLocalSource,
        resolveKey: {
          await DevelopedImageRevision.shared.decodedKeyAsync(
            for: item.id, source: item.thumbnailSource)
        },
        cachedImage: ThumbnailDecoder.cachedImage(forKey:),
        load: { key, showCamera in
          // No arrival animation: a fade per tile, with 20–30 tiles resolving
          // at once, hitches the scroll. An empty answer is retried on a
          // backoff while the cell stays on screen (#5735).
          let image = await ThumbnailRetry.load(
            delays: ThumbnailRetry.schedule(for: item.thumbnailSource),
            onEmpty: { count in
              if ThumbnailRetry.looksUnavailable(afterEmptyAnswers: count) {
                unavailableKey = reloadKey
              }
            }
          ) { () async -> CGImage? in
            let bytes = await provider.thumbnail(for: item.thumbnailSource) { camera in
              let image = await ThumbnailDecoder.image(for: camera, key: "camera:" + key)
              guard !Task.isCancelled, let image else { return }
              // Keep camera pixels under a separate bounded bitmap-cache key so
              // the final authored thumbnail can replace them.
              await showCamera(image)
            }
            guard !Task.isCancelled else { return nil }
            return await ThumbnailDecoder.image(for: bytes, key: key)
          }
          return image.map { ThumbnailDecoder.latest($0, forKey: key) }
        })
      if outcome == .adopted || outcome == .loaded {
        NotificationCenter.default.post(name: .init("MapleTileShown"), object: item.thumbnailSource.localAssetURL?.lastPathComponent)
        LaunchTimeline.shared.mark(.firstThumbnail)
      }
    }
    .onDisappear {
      tile.disappear()
      unavailableKey = nil
    }
  }

}

/// Attaches `.contextMenu` only when `items` is non-nil — an EMPTY
/// `.contextMenu { }` still shows an empty popup on long-press/right-click,
/// which would regress every grid surface that doesn't opt in (PhotoKit).
struct OptionalContextMenu: ViewModifier {
  let items: AnyView?

  func body(content: Content) -> some View {
    if let items {
      content.contextMenu { items }
    } else {
      content
    }
  }
}

// MARK: - GridCellOverlayView

/// Renders badge overlays from `GridCellOverlays` data. Visual output is
/// byte-identical to the original from LibraryCell.
private struct GridCellOverlayView: View {
  let overlays: GridCellOverlays

  var body: some View {
    ZStack {
      // --- style-specific rating / flag badges ---
      switch overlays.style {
      case .phone:
        phoneBadges
      case .desktop:
        desktopBadges
      }
    }
  }

  // MARK: Phone badge layout (S2 spec)

  /// Green pick dot top-left (4pt inset), ≥4★ gold bottom-left (4pt inset).
  /// No reject badge in v0.1 per the spec.
  /// Matches `LibraryCell.phoneBadgeOverlay` exactly.
  @ViewBuilder
  private var phoneBadges: some View {
    let stars = overlays.rating
    let isPick = overlays.flag == .pick

    if isPick {
      ZStack(alignment: .topLeading) {
        Color.clear
        Circle()
          .fill(MapleTokens.successText)
          .frame(width: 6, height: 6)
          .padding(4)
      }
    }

    if stars >= 4 {
      ZStack(alignment: .bottomLeading) {
        Color.clear
        HStack(spacing: 1) {
          ForEach(0..<stars, id: \.self) { _ in
            MuiIcon(name: "star", size: .xs, filled: true)
              .scaleEffect(6 / 14)
              .frame(width: 6, height: 6)
              .font(.system(size: 6))
              .foregroundStyle(MapleTokens.star)
          }
        }
        .padding(4)
      }
    }
  }

  // MARK: Desktop badge layout (iPad / Mac)

  /// The Transit tile mark (#6699): a pick flag or reject glyph, then a
  /// star and the rating's number, in over-photo ink at the bottom-leading
  /// corner. A tile with neither carries no mark.
  @ViewBuilder
  private var desktopBadges: some View {
    let stars = overlays.rating
    let flag = overlays.flag ?? .none

    if flag != .none || stars > 0 {
      ZStack(alignment: .bottomLeading) {
        Color.clear
        HStack(spacing: TransitTokens.space[0]) {
          switch flag {
          case .pick: MuiIcon(name: "flag", size: .xs)
          case .reject:
            MuiIcon(name: "block", size: .xs).padding(.trailing, TransitTokens.space[0])
          case .none: EmptyView()
          }
          if stars > 0 {
            MuiIcon(name: "star", size: .xs)
            Text("\(stars)")
              .font(MuiTokens.transitFont(TransitTokens.Typography.label))
          }
        }
        .foregroundStyle(MuiTokens.overPhotoInk)
        .shadow(color: MuiTokens.overPhotoPlate, radius: 2, y: 1)
        .padding(TransitTokens.space[1])
        .accessibilityHidden(true)
      }
    }
  }
}

// MARK: - DragPayloadModifier

/// Attaches a drag source when `payload` is non-nil (#2646); a no-op
/// otherwise, so cells that never opt into dragging (`dragPayload` left at
/// its `nil` default) don't pay for a drag-session gesture recognizer at
/// all. The preview (#2779) is the dragged tile's thumbnail via
/// `AssetDragPreview`, with a "N Photos" count badge overlaid only when the
/// payload carries more than one asset — a single-asset drag shows just the
/// thumbnail, matching the design doc's Finder/Photos convention.
struct DragPayloadModifier: ViewModifier {
  let id: String
  let payload: DraggedAssetPayload?
  /// The cell's already-decoded thumbnail, passed through from
  /// `PhotoThumbnailCell.body` so the preview closure does no decode work
  /// of its own. `nil` renders `AssetDragPreview`'s placeholder.
  let thumbnail: CGImage?

  func body(content: Content) -> some View {
    if let payload {
      #if os(macOS)
        content.modifier(MacCellDragRegistration(id: id, payload: payload, thumbnail: thumbnail))
      #else
        content.draggable(payload) {
          AssetDragPreview(thumbnail: thumbnail, count: payload.ids.count)
        }
      #endif
    } else {
      content
    }
  }
}

// MARK: - Previews

#Preview("Phone — pick + 4★ selected") {
  let overlays = GridCellOverlays(rating: 4, flag: .pick, style: .phone)
  let item = PhotoGridItem(
    id: "p1", displayName: "IMG_0001.dng",
    thumbnailSource: .photoKit(localID: "x"), overlays: overlays)
  PhotoThumbnailCell(
    item: item,
    provider: .preview(),
    displayMode: .fill,
    isSelected: true
  )
  .frame(width: 120, height: 120)
  .padding()
  .background(MapleTokens.bg)
}

#Preview("Desktop — reject + 3★") {
  let overlays = GridCellOverlays(rating: 3, flag: .reject, style: .desktop)
  let item = PhotoGridItem(
    id: "d1", displayName: "IMG_0002.dng",
    thumbnailSource: .photoKit(localID: "y"), overlays: overlays)
  PhotoThumbnailCell(
    item: item,
    provider: .preview(),
    displayMode: .fill,
    isSelected: false
  )
  .frame(width: 180, height: 180)
  .padding()
  .background(MapleTokens.bg)
}

#Preview("Multi-select — checked") {
  let overlays = GridCellOverlays(rating: 0, flag: nil, style: .desktop)
  let item = PhotoGridItem(
    id: "ms1", displayName: "IMG_0010.dng",
    thumbnailSource: .photoKit(localID: "z"), overlays: overlays)
  PhotoThumbnailCell(
    item: item,
    provider: .preview(),
    displayMode: .fill,
    isSelected: true,
    multiSelectChecked: true
  )
  .frame(width: 180, height: 180)
  .padding()
  .background(MapleTokens.bg)
}

#Preview("Multi-select — unchecked") {
  let overlays = GridCellOverlays(rating: 0, flag: nil, style: .desktop)
  let item = PhotoGridItem(
    id: "ms2", displayName: "IMG_0011.dng",
    thumbnailSource: .photoKit(localID: "w"), overlays: overlays)
  PhotoThumbnailCell(
    item: item,
    provider: .preview(),
    displayMode: .fill,
    isSelected: false,
    multiSelectChecked: false
  )
  .frame(width: 180, height: 180)
  .padding()
  .background(MapleTokens.bg)
}
