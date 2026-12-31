// LibraryHostSlots.swift — the places a host app may add its own views to
// the library (#6344).
//
// A second app builds its library from these views but cannot edit them, so
// what it adds goes through here. Delivered as an environment value, like
// the library's other host hooks; every slot is `nil` by default, and a
// `nil` slot leaves the view exactly as Maple draws it.

import MapleLibrary
import SwiftUI

public struct LibraryHostSlots {
  /// Drawn above the grid's content while a local folder is on screen
  /// (`BrowseViewModel.currentFolderURL`). With a header, a local folder
  /// that holds no photos and no folders shows the header, not the empty
  /// state.
  public var folderHeader: (@MainActor (URL) -> AnyView)?
  /// Asked for the local folder on screen: `true` leaves out the grid's own
  /// strip of sub-folders, for a host that draws them itself in its header.
  public var hidesSubfolders: (@MainActor (URL) -> Bool)?
  /// Wraps the whole grid, so the host can put a panel beside or over it.
  public var gridContainer: (@MainActor (AnyView) -> AnyView)?
  /// Asked on a photo tap before the grid opens it. `true` means the host
  /// handled the tap; the photo is selected either way.
  public var onOpenAsset: (@MainActor (AssetRef) -> Bool)?
  /// Drawn under the selected folder's row in the sources tree, given the
  /// folder and the row's depth.
  public var selectedFolderAccessory: (@MainActor (URL, Int) -> AnyView)?
  /// The host's own sections of the sources tree, drawn after Maple's. A
  /// row selects itself by setting the binding to `.host` with its own
  /// value, and is the highlighted row while the binding holds that value.
  public var sourceSections: (@MainActor (Binding<LibrarySelection>) -> AnyView)?
  /// The host's own sections drawn before Maple's, at the top of the
  /// sources tree, with the same selection contract as `sourceSections`.
  public var leadingSourceSections: (@MainActor (Binding<LibrarySelection>) -> AnyView)?
  /// Drawn at the end of the Info pane for the photo it shows: what only
  /// the host knows about that photo.
  public var infoAccessory: (@MainActor (AssetRef) -> AnyView)?
  /// `true` leaves Maple's Photos Library section out of the sources tree,
  /// for a host that offers the device library from its own section. That
  /// host's row is then the way to the permission panel (#2454).
  public var hidesPhotosSection: Bool
  /// `true` puts the number of photos beside the phone grid's filter button,
  /// in a row above the photos and above any `folderHeader`, also while
  /// selecting. For a host whose own navigation names the folder.
  public var showsPhotoCount: Bool

  public init(
    folderHeader: (@MainActor (URL) -> AnyView)? = nil,
    hidesSubfolders: (@MainActor (URL) -> Bool)? = nil,
    gridContainer: (@MainActor (AnyView) -> AnyView)? = nil,
    onOpenAsset: (@MainActor (AssetRef) -> Bool)? = nil,
    selectedFolderAccessory: (@MainActor (URL, Int) -> AnyView)? = nil,
    sourceSections: (@MainActor (Binding<LibrarySelection>) -> AnyView)? = nil,
    leadingSourceSections: (@MainActor (Binding<LibrarySelection>) -> AnyView)? = nil,
    infoAccessory: (@MainActor (AssetRef) -> AnyView)? = nil,
    hidesPhotosSection: Bool = false,
    showsPhotoCount: Bool = false
  ) {
    self.folderHeader = folderHeader
    self.hidesSubfolders = hidesSubfolders
    self.gridContainer = gridContainer
    self.onOpenAsset = onOpenAsset
    self.selectedFolderAccessory = selectedFolderAccessory
    self.sourceSections = sourceSections
    self.leadingSourceSections = leadingSourceSections
    self.infoAccessory = infoAccessory
    self.hidesPhotosSection = hidesPhotosSection
    self.showsPhotoCount = showsPhotoCount
  }

  /// The folder the header is for: the local folder on screen, when the host
  /// supplies a header.
  @MainActor func headerFolder(in vm: BrowseViewModel) -> URL? {
    folderHeader == nil ? nil : vm.currentFolderURL
  }

  /// A grid that makes way for another while photos are selected keeps its
  /// header until it is gone, so the place it leaves is the one last drawn.
  @MainActor @ViewBuilder
  func header(in vm: BrowseViewModel, keptWhileSelecting: Bool = false) -> some View {
    if keptWhileSelecting || !vm.isSelecting, let folderHeader, let folder = vm.currentFolderURL {
      folderHeader(folder)
    }
  }

  /// A widened search scope lists the photos below instead of the folders.
  @MainActor func showsSubfolders(in vm: BrowseViewModel) -> Bool {
    guard vm.searchScope == .folder else { return false }
    guard let hidesSubfolders, let folder = vm.currentFolderURL else { return true }
    return !hidesSubfolders(folder)
  }

  @MainActor @ViewBuilder
  func contained(_ grid: some View) -> some View {
    if let gridContainer {
      gridContainer(AnyView(grid))
    } else {
      grid
    }
  }

  @MainActor func hostOpens(_ asset: AssetRef) -> Bool {
    onOpenAsset?(asset) ?? false
  }
}

extension EnvironmentValues {
  @Entry public var libraryHostSlots = LibraryHostSlots()
}
