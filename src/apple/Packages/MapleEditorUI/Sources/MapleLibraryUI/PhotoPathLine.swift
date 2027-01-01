// PhotoPathLine.swift — the path line over the foot of an open photo.

import MapleCanvasUI
import MapleUI
import SwiftUI

/// Where an open photo sits, and the ways out of it.
public struct PhotoPath {
  let folders: [URL]
  let folderTitle: String
  let photo: String
  let onFolder: (URL?) -> Void
  let onPreview: (() -> Void)?

  /// `folders` ends with the photo's own folder and is empty for a source
  /// without folders, which goes by `folderTitle`. `onFolder` gets the folder
  /// pressed, nil for the photo's own. `onPreview` is the editor's way back to
  /// Preview; Preview itself has none.
  public init(
    folders: [URL], folderTitle: String, photo: String, onFolder: @escaping (URL?) -> Void,
    onPreview: (() -> Void)? = nil
  ) {
    self.folders = folders
    self.folderTitle = folderTitle
    self.photo = photo
    self.onFolder = onFolder
    self.onPreview = onPreview
  }

  var ownFolder: String { folders.last?.lastPathComponent ?? folderTitle }

  /// The folders above the photo's own. A narrow window leaves them out.
  func above(width: CGFloat) -> [URL] { width < 760 ? [] : folders.dropLast() }
}

extension View {
  /// Runs the path line along the foot of Preview or the editor in place of
  /// their Close button. The photo fills the window beneath it, in the same
  /// place in both, and the controls stand above it. Nothing on it can be
  /// pressed while `isBusy`: leaving then would drop an edit half saved.
  public func photoPathLine(_ path: PhotoPath, isBusy: Bool = false) -> some View {
    modifier(PhotoPathLine(path: path, isBusy: isBusy))
  }
}

private struct PhotoPathLine: ViewModifier {
  let path: PhotoPath
  let isBusy: Bool
  @State private var opacity: Double = 1

  private let color = MuiTokens.textMain.opacity(TransitTokens.ink2)

  func body(content: Content) -> some View {
    content
      .environment(\.photoShowsClose, false)
      .environment(\.photoCanvasFillsWindow, true)
      .environment(\.editorShadesFoot, true)
      .onPreferenceChange(PhotoChromeOpacityKey.self) { opacity = $0 }
      .safeAreaInset(edge: .bottom, spacing: 0) {
        GeometryReader { geometry in line(width: geometry.size.width) }
          .frame(height: BrowsePathLine.height)
          .disabled(isBusy)
          .opacity(opacity)
          .allowsHitTesting(opacity > 0)
          .animation(.easeOut(duration: 0.16), value: opacity)
          .environment(\.colorScheme, .dark)
      }
  }

  private func line(width: CGFloat) -> some View {
    HStack(spacing: TransitTokens.space[1]) {
      Button {
        path.onFolder(nil)
      } label: {
        MuiIcon(name: "photo_camera", size: .sm, color: MuiTokens.textMain)
          .frame(width: TransitTokens.target, height: TransitTokens.target)
          .contentShape(Rectangle())
      }
      .buttonStyle(.plain)
      .accessibilityLabel("Back to photos")
      .accessibilityIdentifier("photo-path-photos")
      ForEach(path.above(width: width), id: \.self) { folder in
        PathCrumb(name: folder.lastPathComponent, color: color) { path.onFolder(folder) }
          .accessibilityIdentifier("photo-crumb-\(folder.lastPathComponent)")
      }
      PathCrumb(name: path.ownFolder, color: color) { path.onFolder(nil) }
        .accessibilityIdentifier(path.onPreview == nil ? "preview-back" : "photo-crumb-folder")
      if let onPreview = path.onPreview {
        PathCrumb(name: path.photo, color: color, onOpen: onPreview)
          .accessibilityIdentifier("editor-back")
        PathHere(name: "Editor")
      } else {
        PathHere(name: path.photo)
      }
      Spacer(minLength: 0)
    }
    .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
    .dynamicTypeSize(...DynamicTypeSize.accessibility2)
    .padding(.horizontal, width < 760 ? TransitTokens.space[1] : TransitTokens.space[3])
    .accessibilityElement(children: .contain)
    .accessibilityLabel("Where you are")
    .accessibilityIdentifier("photo-path-line")
  }
}
