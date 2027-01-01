import MapleLibraryUI
import SwiftUI

/// What a pane window under 768 points does with its sidebar (#6941): the
/// photos have the whole width until the path line's camera opens it.
struct NarrowPane: Equatable {
  private(set) var isNarrow = false
  private(set) var isMeasured = false
  private var wideVisibility = NavigationSplitViewVisibility.all
  /// The one column a compact window has room for.
  var compactColumn = NavigationSplitViewColumn.detail

  /// The sidebar's state beside the photos once an open photo closes.
  var visibilityWhileBrowsing: NavigationSplitViewVisibility { isNarrow ? .detailOnly : .all }

  /// What the sidebar becomes when the system, not the path line's camera, asks
  /// for `wanted`. The system opens it by itself at launch in a narrow window.
  func answer(
    toSystem wanted: NavigationSplitViewVisibility, showing: NavigationSplitViewVisibility
  ) -> NavigationSplitViewVisibility {
    isNarrow && wanted != .detailOnly ? showing : wanted
  }

  /// Hides the sidebar when the window becomes narrow and puts it back as it
  /// was when the window widens. `showing` is the sidebar's state now.
  mutating func resize(
    toNarrow narrow: Bool, showing: NavigationSplitViewVisibility
  ) -> NavigationSplitViewVisibility {
    isMeasured = true
    guard narrow != isNarrow else { return showing }
    isNarrow = narrow
    guard narrow else { return wideVisibility }
    wideVisibility = showing
    return .detailOnly
  }
}

extension AppShell {
  /// The folder screen's head and path line on the Mac and iPad (#6791).
  var browseHeaderModel: BrowseHeaderModel? {
    #if os(iOS)
      let isCompact = horizontalSizeClass == .compact
      let isSidebarVisible =
        isCompact
        ? narrowPane.compactColumn == .sidebar
        : columnVisibility == .all || columnVisibility == .doubleColumn
      let onBack = browseParentFolderAction
    #else
      let isSidebarVisible = columnVisibility != .detailOnly
      let onBack: (() -> Void)? = nil
    #endif
    return BrowseHeaderModel(
      title: libraryTitle,
      displayMode: $browseDisplayMode,
      onBack: onBack,
      isSidebarVisible: isSidebarVisible,
      onSettings: { showAppSettings() },
      onToggleSidebar: {
        withAnimation {
          #if os(iOS)
            if isCompact {
              narrowPane.compactColumn = isSidebarVisible ? .detail : .sidebar
              return
            }
          #endif
          columnVisibility = isSidebarVisible ? .detailOnly : .all
        }
      },
      onAddFolder: { showFilePicker = true },
      onNewFolder: currentRootBookmark.map { bookmark in
        { createLocalFolder(name: $1, in: $0, rootBookmark: bookmark) }
      },
      onImport: droneImportAction,
      // The shell draws it, along the foot of the sidebar too.
      showsPathLine: false,
      showsInCompact: true
    )
  }

  var visibilityWhileBrowsing: NavigationSplitViewVisibility {
    #if os(iOS)
      narrowPane.visibilityWhileBrowsing
    #else
      .all
    #endif
  }

  /// The sidebar's state as the split view reads and changes it.
  var splitVisibilityBinding: Binding<NavigationSplitViewVisibility> {
    #if os(iOS)
      Binding {
        columnVisibility
      } set: {
        columnVisibility = narrowPane.answer(toSystem: $0, showing: columnVisibility)
      }
    #else
      $columnVisibility
    #endif
  }

  var compactColumnBinding: Binding<NavigationSplitViewColumn> {
    #if os(iOS)
      $narrowPane.compactColumn
    #else
      .constant(.detail)
    #endif
  }

  /// Brings the photos forward in a window with room for one column.
  func showPhotosInCompactPane() {
    #if os(iOS)
      narrowPane.compactColumn = .detail
    #endif
  }

  #if os(iOS)
    func paneResized(isNarrow: Bool) {
      let visibility = narrowPane.resize(
        toNarrow: isNarrow, showing: isImageOpen ? .all : columnVisibility)
      if !isImageOpen { columnVisibility = visibility }
    }
  #endif
}
