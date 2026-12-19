// PreviewBar.swift — Airport 5.4's viewer bar, on the Mac.
//
// It lies over the foot of the photo on a dark gradient: the title in Lato
// Light with the camera line under it, the folder's filmstrip with the current
// frame taller and ringed in white, then the stars and a white Edit pill.
// Narrower than 1100 pt the strip takes its own row above the title.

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
  let onSelect: (AssetRef) -> Void
  let onEdit: () -> Void

  @State private var exifLine = ""

  private var isRoomy: Bool { width >= 1100 }
  private var space: [CGFloat] { AirportTokens.space }

  var body: some View {
    Group {
      if isRoomy {
        HStack(alignment: .bottom, spacing: 28) {
          meta.frame(maxWidth: width * 0.38, alignment: .leading).fixedSize(
            horizontal: true, vertical: false
          )
          .padding(.bottom, 6)
          strip
          Spacer(minLength: 0)
          actions.padding(.bottom, space[3])
        }
        .padding(EdgeInsets(top: 56, leading: space[5], bottom: space[4], trailing: space[5]))
      } else {
        VStack(alignment: .leading, spacing: 14) {
          strip
          HStack(alignment: .bottom, spacing: space[3]) {
            meta.frame(maxWidth: .infinity, alignment: .leading)
            actions
          }
        }
        .padding(EdgeInsets(top: 64, leading: space[4], bottom: 18, trailing: space[4]))
      }
    }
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
      .allowsHitTesting(false)
    }
    .task(id: asset.id) {
      exifLine = ""
      // Only a file on disk: a PhotoKit or server photo would fetch its whole
      // original just to label it, so its camera line waits for Info.
      guard let url = asset.primaryURL else { return }
      let entries = await Task.detached(priority: .utility) {
        ImageMetadataReader.readExifProperties(from: url)
      }.value
      guard !Task.isCancelled else { return }
      exifLine = PreviewExifLine.text(from: entries)
    }
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("preview-bar")
  }

  private var meta: some View {
    VStack(alignment: .leading, spacing: space[1]) {
      Text(asset.displayName)
        .font(
          MuiTokens.airportFont(
            isRoomy ? AirportTokens.Typography.displayS : AirportTokens.Typography.title)
        )
        .foregroundStyle(MuiTokens.textMain)
        .lineLimit(1)
        .truncationMode(.tail)
        .accessibilityIdentifier("preview-filename")
      if !exifLine.isEmpty {
        Text(exifLine)
          .font(MuiTokens.airportFont(AirportTokens.Typography.value))
          .foregroundStyle(MuiTokens.textMain.opacity(AirportTokens.ink2))
          .lineLimit(1)
          .truncationMode(.tail)
          .accessibilityIdentifier("preview-camera-line")
      }
    }
  }

  private var strip: some View {
    PreviewBarStrip(
      assets: assets, activeID: asset.id, source: source, isRoomy: isRoomy, onSelect: onSelect)
  }

  private var actions: some View {
    HStack(spacing: space[3]) {
      PreviewBarStars(session: session)
      Button(action: onEdit) {
        Text("Edit")
          .font(MuiTokens.airportFont(AirportTokens.Typography.body))
          .foregroundStyle(MuiTokens.bg)
          .padding(.horizontal, 22)
          .frame(minWidth: 88, minHeight: 48)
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
            color: MuiTokens.textMain.opacity(star <= stars ? 1 : AirportTokens.ink4)
          )
          .frame(width: 40, height: 44)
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
  let isRoomy: Bool
  let onSelect: (AssetRef) -> Void

  private var size: CGSize {
    isRoomy ? CGSize(width: 96, height: 66) : CGSize(width: 72, height: 52)
  }
  private var currentSize: CGSize {
    isRoomy ? CGSize(width: 100, height: 88) : CGSize(width: 76, height: 68)
  }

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
    return currentSize.width + others * (size.width + AirportTokens.space[0])
  }

  private var frames: some View {
    LazyHStack(alignment: .bottom, spacing: AirportTokens.space[0]) {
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

/// Preview's top controls in Airport 5.4: a round Close at the top right
/// (with Play beside it for a Live Photo), and Info on ⌘I.
struct PreviewTopControls: View {
  let hasClip: Bool
  @Binding var playsMotionClip: Bool
  let onClose: () -> Void
  let onToggleInfo: () -> Void

  var body: some View {
    HStack(spacing: 0) {
      if hasClip {
        roundButton(
          MuiIcon(name: playsMotionClip ? "stop" : "play_arrow", size: .sm),
          label: playsMotionClip ? "Show still photo" : PreviewMotionClip.playLabel,
          id: "preview-motion"
        ) { playsMotionClip.toggle() }
      }
      roundButton(
        MuiIcon(name: "close", size: .sm), label: "Close", id: "preview-back", action: onClose
      )
    }
    .padding(AirportTokens.space[3])
    .background {
      Button("Photo information", action: onToggleInfo)
        .keyboardShortcut("i", modifiers: .command)
        .opacity(0)
        .focusable(false)
        .accessibilityHidden(true)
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

/// Return opens the editor and Escape closes Preview. Key presses, not button
/// shortcuts, so a focused field in the Info pane gets them first.
struct PreviewViewerKeys: ViewModifier {
  let isOn: Bool
  let onEdit: () -> Void
  let onClose: () -> Void

  func body(content: Content) -> some View {
    content
      .onKeyPress(.return) {
        guard isOn else { return .ignored }
        onEdit()
        return .handled
      }
      .onKeyPress(.escape) {
        guard isOn else { return .ignored }
        onClose()
        return .handled
      }
  }
}
