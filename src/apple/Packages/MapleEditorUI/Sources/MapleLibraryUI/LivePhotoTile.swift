import MapleLibrary
import MapleUI
import SwiftUI

/// The text pills stacked in a tile's top-leading corner: HIDDEN and the Live Photo badge.
struct GridCornerBadges: View {
  let overlays: GridCellOverlays

  var body: some View {
    VStack(alignment: .leading, spacing: 3) {
      if overlays.hidden { GridBadgePill { Text("HIDDEN") } }
      if overlays.livePhoto != nil {
        GridBadgePill { Text("LIVE") }.accessibilityLabel("Live Photo")
      }
      if let badge = overlays.badge {
        GridBadgePill { MuiIcon(name: badge.icon, size: .xs) }
          .accessibilityLabel(badge.accessibilityLabel)
      }
    }
  }
}

private struct GridBadgePill<Content: View>: View {
  @ViewBuilder let content: Content

  var body: some View {
    content
      .font(.system(size: 9, weight: .bold))
      .foregroundStyle(.white)
      .padding(.horizontal, 6)
      .padding(.vertical, 3)
      .background(Color.black.opacity(0.6), in: RoundedRectangle(cornerRadius: 3))
      .padding(6)
  }
}

/// Play affordance for the clip half of a Live Photo pair. It sits beside the
/// tile's own tap target, so pressing it never opens Full image, and the
/// player exists only while the clip is playing.
struct LivePhotoClipOverlay: View {
  let item: PhotoGridItem

  @State private var isPlaying = false

  var body: some View {
    if item.overlays.livePhoto == .clip, case .local(let asset, let box) = item.thumbnailSource {
      ZStack {
        if isPlaying {
          MotionClipPlayerView(
            resolveURL: { await LivePhotoClip.playbackURL(for: asset, source: box?.source) },
            isInline: true,
            onFinished: { isPlaying = false }
          )
          .allowsHitTesting(false)
        }
        Button {
          isPlaying.toggle()
        } label: {
          MuiIcon(name: isPlaying ? "stop" : "play_arrow", size: .sm, filled: true)
            .foregroundStyle(.white)
            .frame(width: 32, height: 32)
            .background(Color.black.opacity(0.55), in: Circle())
            .frame(minWidth: 44, minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(isPlaying ? "Stop Live Photo clip" : "Play Live Photo clip")
        .accessibilityIdentifier("grid-live-play-\(item.displayName)")
      }
      .onDisappear { isPlaying = false }
    }
  }
}
