// SourceActions.swift — Open photo and Add folder, fixed under the list of
// sources as on Android, Windows and Linux (#6963).

import MapleFormats
import MapleTheme
import MapleUI
import SwiftUI
import UniformTypeIdentifiers

public struct SourceActions: View {
  let onOpenPhoto: (URL) -> Void
  let onAddFolder: () -> Void
  @State private var isPickingPhoto = false

  /// Every format the grid can open as a photo, cameras' own included.
  public static let photoTypes: [UTType] =
    RAWExtensions.all.union(NonRawImageExtensions.all).sorted()
    .compactMap { UTType(filenameExtension: $0) }

  public init(onOpenPhoto: @escaping (URL) -> Void, onAddFolder: @escaping () -> Void) {
    self.onOpenPhoto = onOpenPhoto
    self.onAddFolder = onAddFolder
  }

  public var body: some View {
    VStack(spacing: 0) {
      Rectangle().fill(MapleTokens.border).frame(height: 0.5)
      MuiTreeRow(label: "Open photo…", icon: "photo", pressed: { isPickingPhoto = true })
        .accessibilityIdentifier("sidebar-open-photo")
      MuiTreeRow(label: "Add folder…", icon: "create_new_folder", pressed: onAddFolder)
        .accessibilityIdentifier("sidebar-add-folder")
    }
    .background(MapleTokens.sidebar)
    .fileImporter(isPresented: $isPickingPhoto, allowedContentTypes: Self.photoTypes) {
      (result: Result<URL, Error>) in
      if case .success(let url) = result { onOpenPhoto(url) }
    }
  }
}
