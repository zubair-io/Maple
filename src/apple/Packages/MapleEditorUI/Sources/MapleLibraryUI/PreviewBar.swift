// PreviewBar.swift — Transit 5.4's viewer bar.
//
// It lies over the foot of the photo on a dark gradient: the title in Lato
// Light with the camera line under it, the folder's filmstrip with the current
// frame taller and ringed in white, then the stars and a white Edit pill.
// Narrower than 1100 pt the strip takes its own row above the title; on a
// compact iPhone the stars and Edit take a third row so the title is never cut.

import MapleCanvasUI
import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

struct PreviewBar: View {
  let asset: AssetRef
  let assets: [AssetRef]
  let source: (any ImageSource)?
  let session: EditSession?
  let width: CGFloat
  let height: CGFloat
  let onSelect: (AssetRef) -> Void
  /// Nil for a movie: the editor can't open one, so the bar offers no Edit.
  let onEdit: (() -> Void)?

  @State private var exifLine = ""

  private var layout: PreviewBarLayout { PreviewBarLayout(width: width, height: height) }
  private var space: [CGFloat] { TransitTokens.space }

  var body: some View {
    Group {
      switch layout {
      case .roomy:
        HStack(alignment: .bottom, spacing: 28) {
          meta.frame(maxWidth: width * 0.38, alignment: .leading).fixedSize(
            horizontal: true, vertical: false
          )
          .padding(.bottom, 6)
          strip
          Spacer(minLength: 0)
          actions.padding(.bottom, space[3])
        }
      case .phone:
        VStack(alignment: .leading, spacing: layout.rowGap) {
          strip
          meta
          HStack(spacing: layout.actionGap) {
            stars
            Spacer(minLength: 0)
            editButton
          }
        }
      case .tablet, .short:
        VStack(alignment: .leading, spacing: layout.rowGap) {
          strip
          HStack(alignment: .bottom, spacing: layout.isSmall ? 12 : space[3]) {
            meta.frame(maxWidth: .infinity, alignment: .leading)
            actions
          }
        }
      }
    }
    .padding(layout.padding)
    .frame(maxWidth: .infinity, alignment: .leading)
    .background(alignment: .bottom) {
      LinearGradient(
        stops: [
          .init(color: MuiTokens.bg.opacity(0.86), location: 0),
          .init(color: MuiTokens.bg.opacity(0.55), location: 0.55),
          .init(color: MuiTokens.bg.opacity(0), location: 1),
        ],
        startPoint: .bottom, endPoint: .top
      )
      .ignoresSafeArea(edges: [.horizontal, .bottom])
      .allowsHitTesting(false)
    }
    .task(id: asset.id) {
      exifLine = ""
      // Only a file on disk: a PhotoKit or server photo would fetch its whole
      // original just to label it, so its camera line waits for Info.
      guard let url = asset.primaryURL else { return }
      let entries = try? await FileReads.run(url, qos: .utility) {
        ImageMetadataReader.readExifProperties(from: url)
      }
      guard let entries, !Task.isCancelled else { return }
      exifLine = PreviewExifLine.text(from: entries)
    }
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("preview-bar")
  }

  private var meta: some View {
    VStack(alignment: .leading, spacing: space[1]) {
      Text(asset.displayName)
        .font(layout.titleFont)
        .foregroundStyle(MuiTokens.textMain)
        .lineLimit(1)
        .truncationMode(.tail)
        .accessibilityIdentifier("preview-filename")
      if !exifLine.isEmpty {
        Text(exifLine)
          .font(PreviewBarLayout.cameraLineFont)
          .tracking(PreviewBarLayout.cameraLineTracking)
          .foregroundStyle(MuiTokens.textMain.opacity(TransitTokens.ink2))
          .lineLimit(layout == .phone ? 2 : 1)
          .truncationMode(.tail)
          .accessibilityIdentifier("preview-camera-line")
      }
    }
    // A swipe, pinch or pull-down that starts on the words reaches the photo.
    .allowsHitTesting(false)
  }

  private var strip: some View {
    PreviewBarStrip(
      assets: assets, activeID: asset.id, source: source, size: layout.frameSize,
      currentSize: layout.currentFrameSize, onSelect: onSelect)
  }

  private var actions: some View {
    HStack(spacing: layout.actionGap) {
      stars
      editButton
    }
  }

  private var stars: some View {
    PreviewBarStars(session: session, starWidth: layout.starWidth)
  }

  @ViewBuilder private var editButton: some View {
    if let onEdit {
      Button(action: onEdit) {
        Text("Edit")
          .font(PreviewBarLayout.editFont)
          .foregroundStyle(MuiTokens.bg)
          .padding(.horizontal, layout.editPadding)
          .frame(minWidth: layout.editMinSize.width, minHeight: layout.editMinSize.height)
          .background(Capsule().fill(MuiTokens.textMain))
          .contentShape(Capsule())
      }
      .buttonStyle(.plain)
      .accessibilityLabel("Edit photo")
      .accessibilityIdentifier("preview-edit")
    }
  }
}

/// Five stars that set the photo's rating; tapping the current rating
/// clears it, as the Info pane's stars do.
private struct PreviewBarStars: View {
  let session: EditSession?
  let starWidth: CGFloat

  private var stars: Int { session?.culling.stars ?? 0 }
  private var isDisabled: Bool { session == nil || session?.sidecarLoadFailed == true }

  var body: some View {
    HStack(spacing: 0) {
      ForEach(1...5, id: \.self) { star in
        Button {
          session?.culling.stars = star == stars ? 0 : star
        } label: {
          MuiIcon(
            name: "star", size: .sm, filled: true,
            color: MuiTokens.textMain.opacity(star <= stars ? 1 : TransitTokens.ink4)
          )
          .frame(width: starWidth, height: 44)
          .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(star) \(star == 1 ? "star" : "stars")")
        .accessibilityAddTraits(star <= stars ? .isSelected : [])
      }
    }
    .disabled(isDisabled)
    .accessibilityElement(children: .contain)
    .accessibilityLabel("Rating")
    .accessibilityValue("\(stars) of 5")
    .accessibilityIdentifier("preview-stars")
  }
}

/// The folder's photos in a row; the current one is taller, at full
/// opacity, with a white ring, and stays in view as it changes.
private struct PreviewBarStrip: View {
  let assets: [AssetRef]
  let activeID: AssetRef.ID
  let source: (any ImageSource)?
  let size: CGSize
  let currentSize: CGSize
  let onSelect: (AssetRef) -> Void

  var body: some View {
    ScrollViewReader { proxy in
      ScrollView(.horizontal, showsIndicators: false) { frames }
        .frame(maxWidth: framesWidth, minHeight: currentSize.height, alignment: .leading)
        .fixedSize(horizontal: false, vertical: true)
        .onAppear { proxy.scrollTo(activeID) }
        .onChange(of: activeID) { _, id in
          withAnimation(MapleTokens.Motion.chromeHide) { proxy.scrollTo(id) }
        }
    }
    .accessibilityElement(children: .contain)
    .accessibilityLabel("Photos in this folder")
    .accessibilityIdentifier("preview-filmstrip")
  }

  /// The row's whole width, so a short folder's strip is no wider than its
  /// frames and leaves the rest of the bar to the photo's gestures.
  private var framesWidth: CGFloat {
    let others = CGFloat(max(assets.count - 1, 0))
    return currentSize.width + others * (size.width + TransitTokens.space[0])
  }

  private var frames: some View {
    LazyHStack(alignment: .bottom, spacing: TransitTokens.space[0]) {
      ForEach(assets) { item in
        frame(item, isCurrent: item.id == activeID)
      }
    }
  }

  private func frame(_ item: AssetRef, isCurrent: Bool) -> some View {
    let box = isCurrent ? currentSize : size
    return Button {
      onSelect(item)
    } label: {
      AsyncThumbnail(asset: item, source: source) { image in
        ZStack {
          MuiTokens.surface
          if let image {
            Image(decorative: image, scale: 1)
              .resizable()
              .aspectRatio(contentMode: .fill)
          }
        }
        .frame(width: box.width, height: box.height)
        .clipShape(RoundedRectangle(cornerRadius: 2))
        .overlay {
          if isCurrent {
            RoundedRectangle(cornerRadius: 2).strokeBorder(MuiTokens.textMain, lineWidth: 2)
          }
        }
      }
      .opacity(isCurrent ? 1 : 0.72)
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .id(item.id)
    .accessibilityLabel(item.displayName)
    .accessibilityAddTraits(isCurrent ? .isSelected : [])
    .accessibilityIdentifier("preview-filmstrip-\(item.displayName)")
  }
}

extension EnvironmentValues {
  /// Whether Preview shows its Info button beside Close. Maple's Mac app opens Info with ⌘I
  /// alone; a host whose Mac has no other way in turns the button on.
  #if os(macOS)
    @Entry public var previewShowsInfoButton = false
  #else
    @Entry public var previewShowsInfoButton = true
  #endif
}

/// Preview's top controls in Transit 5.4: a round Close at the top right,
/// with Play beside it for a Live Photo. Touch screens show Info there too;
/// the Mac keeps the photo clear and opens Info with ⌘I.
struct PreviewTopControls: View {
  let hasClip: Bool
  @Binding var playsMotionClip: Bool
  let isInfoOpen: Bool
  let onClose: () -> Void
  let onToggleInfo: () -> Void
  @Environment(\.previewShowsInfoButton) private var showsInfoButton
  @Environment(\.photoShowsClose) private var showsClose

  var body: some View {
    #if os(macOS)
      buttons
        .padding(TransitTokens.space[3])
        .frame(maxWidth: .infinity, alignment: .trailing)
        .background {
          Button("Photo information", action: onToggleInfo)
            .keyboardShortcut("i", modifiers: .command)
            .opacity(0)
            .focusable(false)
            .accessibilityHidden(true)
        }
    #else
      buttons
        .padding(.horizontal, TransitTokens.space[3])
        .frame(maxWidth: .infinity, alignment: .trailing)
        .statusRowHeaderPlacement(surface: "preview")
    #endif
  }

  private var buttons: some View {
    HStack(spacing: TransitTokens.space[1]) {
      if hasClip {
        roundButton(
          MuiIcon(name: playsMotionClip ? "stop" : "play_arrow", size: .sm),
          label: playsMotionClip ? "Show still photo" : PreviewMotionClip.playLabel,
          id: "preview-motion"
        ) { playsMotionClip.toggle() }
      }
      if showsInfoButton {
        roundButton(
          MuiIcon(name: "info", size: .sm, filled: isInfoOpen), label: "Photo information",
          id: "preview-info", action: onToggleInfo
        )
        #if !os(macOS)
          // The Mac's shortcut is in `body`, there with or without the button.
          .keyboardShortcut("i", modifiers: .command)
        #endif
        .accessibilityAddTraits(isInfoOpen ? .isSelected : [])
      }
      if showsClose {
        roundButton(
          MuiIcon(name: "close", size: .sm), label: "Close", id: "preview-back", action: onClose
        )
      }
    }
  }

  private func roundButton(
    _ icon: some View, label: String, id: String, action: @escaping () -> Void
  ) -> some View {
    Button(action: action) {
      icon
        .foregroundStyle(MuiTokens.textMain)
        .frame(width: 48, height: 48)
        .background(Circle().fill(MuiTokens.surface.opacity(0.92)))
        .shadow(color: MuiTokens.overPhotoPlate, radius: 5, y: 1)
        .contentShape(Circle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel(label)
    .accessibilityIdentifier(id)
  }
}

/// Return opens the editor, except on a movie, and Escape closes Preview. Key
/// presses, not button shortcuts, so a focused field in the Info pane gets
/// them first.
struct PreviewViewerKeys: ViewModifier {
  let onEdit: (() -> Void)?
  let onClose: () -> Void

  func body(content: Content) -> some View {
    content
      .onKeyPress(.return) {
        guard let onEdit else { return .ignored }
        onEdit()
        return .handled
      }
      .onKeyPress(.escape) {
        onClose()
        return .handled
      }
  }
}
