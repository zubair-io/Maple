// LibrarySidebarRows.swift — the row and header views the sources tree is built from

import MapleLibrary
import MapleTheme
import MapleUI
import Photos
import SwiftUI
#if os(macOS)
  import AppKit
#endif

extension EnvironmentValues {
  /// Always true where the sidebar is a fixed column (Mac, iPad); only the
  /// iPhone drawer sets it from its open state.
  @Entry public var isSidebarPresented = true
}

// MARK: - SelectedFolderRowPreferenceKey

struct SelectedFolderRowPreferenceKey: PreferenceKey {
  static var defaultValue: String? = nil
  static func reduce(value: inout String?, nextValue: () -> String?) {
    value = nextValue() ?? value
  }
}

extension View {
  /// Marks a row a host section draws in the sources tree. While
  /// `isSelected`, the tree keeps the row in view, as it does for Maple's
  /// own folder rows: it scrolls to it when it becomes the selected row and
  /// when the iPhone drawer opens. `id` must be unique in the tree.
  public func sourcesTreeRow(id: String, isSelected: Bool) -> some View {
    self.id(id)
      .preference(key: SelectedFolderRowPreferenceKey.self, value: isSelected ? id : nil)
  }
}

// MARK: - SectionHeaderRow

struct SectionHeaderRow<Trailing: View>: View {
  let title: String
  @Binding var isOpen: Bool
  @ViewBuilder let trailing: () -> Trailing

  init(
    title: String, isOpen: Binding<Bool>,
    @ViewBuilder trailing: @escaping () -> Trailing = { EmptyView() }
  ) {
    self.title = title
    self._isOpen = isOpen
    self.trailing = trailing
  }

  var body: some View {
    Button(action: { withAnimation(.easeInOut(duration: 0.15)) { isOpen.toggle() } }) {
      HStack(spacing: 6) {
        MuiIcon(name: "expand_more", size: .xs)
          .font(.system(size: 11, weight: .semibold))
          .foregroundStyle(MapleTokens.textMuted)
          .rotationEffect(.degrees(isOpen ? 0 : -90))
        Text(title.uppercased())
          .font(MapleTokens.Typography.eyebrow)
          .tracking(1.4)
          .foregroundStyle(MapleTokens.textMuted)
        Spacer()
        trailing()
      }
      .padding(.horizontal, MapleTokens.Spacing.rowHorizontal)
      .frame(height: MapleTokens.Spacing.sectionHeaderHeight, alignment: .leading)
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
  }
}

// MARK: - AddButton

struct AddButton: View {
  let action: () -> Void
  var body: some View {
    Button(action: action) {
      MuiIcon(name: "add", size: .xs)
        .font(.system(size: 14, weight: .semibold))
        .foregroundStyle(MapleTokens.textMuted)
        .frame(width: 28, height: 28)
        .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
  }
}

// MARK: - NavItem

struct NavItem: View {
  let icon: String
  let label: String
  let isSelected: Bool
  var indent: CGFloat = 28
  let action: () -> Void

  var body: some View {
    Button(action: action) {
      HStack(spacing: MapleTokens.Spacing.iconLabelGap) {
        MuiIcon(name: icon, size: .sm)
          .font(.system(size: 16))
          .foregroundStyle(isSelected ? MapleTokens.primary : MapleTokens.textMuted)
          .frame(width: 22)
        Text(label)
          .font(MapleTokens.Typography.rowLabel)
          .foregroundStyle(isSelected ? MapleTokens.primary : MapleTokens.textMain)
          .lineLimit(1)
          .truncationMode(.middle)
        Spacer()
      }
      .padding(.leading, indent)
      .padding(.trailing, MapleTokens.Spacing.rowHorizontal)
      .padding(.vertical, MapleTokens.Spacing.rowVertical)
      .background(isSelected ? MapleTokens.bgActive : Color.clear)
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel(label)
    .accessibilityAddTraits(isSelected ? [.isSelected] : [])
  }
}

// MARK: - SMBShareSection

/// A saved SMB share, rendered as a lazy-expanding subfolder tree
/// (`SMBFolderTreeRow`, #2697) rather than the flat single leaf it used to
/// be. Owns the per-share tree state (`listingCache`/`expanded`) so
/// disclosure state and fetched listings survive sibling re-renders.
struct SMBShareSection: View {
  let share: SMBCredentialStore.SavedShare
  let isSelected: Bool
  let onPick: () -> Void
  let onListDir: (SMBCredentialStore.SavedShare, String) async -> [SMBFileOperations.DirEntry]?
  let onCreateFolder: (String, String) -> Void
  let onRenameFolder: (String, String) -> Void
  let onTrashFolder: (String) -> Void
  /// "Move Folder to…" (#2847), subfolder rows only.
  var onMoveFolder: ((String) -> Void)? = nil
  /// Drag-onto-source-tree (#2646), onto the share ROOT — SMB has no
  /// per-subfolder drop target yet (`AssetDropDestination.smb` carries
  /// only a `SavedShare`, no path; see `AssetDropTypes.swift`).
  var onDropAssets: (Set<AssetRef.ID>?, Bool) -> Void = { _, _ in }
  /// OS file/folder drop-to-mount (#2649). See `LibrarySidebar.onDropURLs`.
  var onDropURLs: ([URL]) -> Bool = { _ in false }
  var selectedAssetCount: Int = 0
  var refreshGeneration: Int = 0
  /// "Show Trash…" (#2653) — SMB always uses `.maple/trash` (no OS
  /// recycle bin over a network share). `nil` suppresses the menu item.
  var onShowTrash: (() -> Void)? = nil

  @State private var listingCache: [String: [SMBFileOperations.DirEntry]] = [:]
  @State private var expanded: Set<String> = []

  var body: some View {
    SMBFolderTreeRow(
      share: share,
      path: "/",
      displayName: "\(share.host) / \(share.share)",
      depth: 0,
      onListDir: onListDir,
      onPick: { _ in onPick() },
      isSelected: isSelected,
      listingCache: $listingCache,
      expanded: $expanded,
      refreshGeneration: refreshGeneration,
      onCreateFolder: { _, path, name in onCreateFolder(path, name) },
      onRenameFolder: { _, path, newName in onRenameFolder(path, newName) },
      onTrashFolder: { _, path in onTrashFolder(path) },
      onMoveFolder: onMoveFolder.map { callback in { _, path in callback(path) } },
      onShowTrash: onShowTrash.map { callback in { _ in callback() } },
      onDropAssets: { _, ids, isCopy in onDropAssets(ids, isCopy) },
      onDropURLs: onDropURLs,
      selectedAssetCount: selectedAssetCount
    )
  }
}

// MARK: - SavedFolderRow (unused — kept for reference, legacy breadcrumb)
//
// The sidebar renders the saved top-level folder PLUS a chain of its
// ancestors down to the currently-open sub-folder — so the sidebar always
// mirrors what the grid is showing. No filesystem walk: the breadcrumb is
// derived purely from `selectedPath`'s URL path components. When the user
// is browsing the saved root itself, only one row shows.

struct SavedFolderRow: View {
  let folder: SavedFolder
  /// Absolute path of the currently-selected folder. May be a descendant
  /// of `folder.path`, the root itself, or unrelated (in which case we
  /// render only the saved root row).
  let selectedPath: String?
  /// Tap on the saved root row.
  let onTap: () -> Void
  /// Tap on a breadcrumb ancestor row (a folder inside the saved root).
  let onTapAncestor: (URL) -> Void
  let onRemove: () -> Void

  /// URLs from the saved root down to `selectedPath`, inclusive of both
  /// ends. If `selectedPath` is not a descendant of the saved root, the
  /// chain collapses to just the root.
  private var chain: [URL] {
    let root = URL(fileURLWithPath: folder.path)
    guard let selected = selectedPath, selected != folder.path else {
      return [root]
    }
    let rootComponents = root.pathComponents
    let selectedURL = URL(fileURLWithPath: selected)
    let selectedComponents = selectedURL.pathComponents
    // Must be strictly a descendant of root; otherwise collapse.
    guard selectedComponents.count > rootComponents.count,
      Array(selectedComponents.prefix(rootComponents.count)) == rootComponents
    else {
      return [root]
    }
    var urls: [URL] = [root]
    for i in rootComponents.count..<selectedComponents.count {
      urls.append(urls.last!.appendingPathComponent(selectedComponents[i]))
    }
    return urls
  }

  var body: some View {
    VStack(alignment: .leading, spacing: 0) {
      ForEach(chain.indices, id: \.self) { i in
        let url = chain[i]
        let depth = i
        row(url: url, depth: depth, isRoot: depth == 0)
      }
    }
  }

  @ViewBuilder
  private func row(url: URL, depth: Int, isRoot: Bool) -> some View {
    let isSelected = (selectedPath == url.path) || (selectedPath == nil && isRoot)
    let label = isRoot ? folder.displayName : url.lastPathComponent

    Button {
      if isRoot { onTap() } else { onTapAncestor(url) }
    } label: {
      HStack(spacing: 6) {
        MuiIcon(name: "folder", size: .xs)
          .font(.system(size: 10))
          .foregroundStyle(isSelected ? MapleTokens.primary : MapleTokens.textMuted)
        Text(label)
          .font(.system(size: 11))
          .foregroundStyle(isSelected ? MapleTokens.primary : MapleTokens.textMain)
          .lineLimit(1)
          .truncationMode(.middle)
        Spacer()
      }
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .padding(.leading, 12 + CGFloat(depth) * 14)
    .padding(.trailing, 10)
    .padding(.vertical, 5)
    .background(isSelected ? MapleTokens.bgActive : Color.clear)
    .contextMenu {
      if isRoot {
        Button("Remove from list", role: .destructive, action: onRemove)
      }
    }
    .accessibilityLabel(label)
    .accessibilityAddTraits(isSelected ? [.isSelected] : [])
  }
}

// MARK: - DisclosureRow (connections)

struct DisclosureRow<Content: View>: View {
  let icon: String
  let label: String
  let hasChildren: Bool
  /// When nil, the trailing "+" button is suppressed — used for read-only
  /// groups (e.g. Self Hosted, which gains new servers only via Settings).
  let onAdd: (() -> Void)?
  @ViewBuilder let content: () -> Content

  @State private var expanded = true

  var body: some View {
    VStack(alignment: .leading, spacing: 0) {
      HStack(spacing: 4) {
        if hasChildren {
          Button(action: { withAnimation(.easeInOut(duration: 0.12)) { expanded.toggle() } }) {
            MuiIcon(name: "chevron_right", size: .xs)
              .scaleEffect(8 / 14)
              .frame(width: 8, height: 8)
              .font(.system(size: 8, weight: .semibold))
              .foregroundStyle(MapleTokens.textMuted)
              .opacity(0.5)
              .rotationEffect(.degrees(expanded ? 90 : 0))
              .frame(width: 10, height: 10)
          }
          .buttonStyle(.plain)
        } else {
          Spacer().frame(width: 10)
        }

        Button(action: { onAdd?() }) {
          HStack(spacing: 6) {
            MuiIcon(name: icon, size: .xs)
              .font(.system(size: 10))
              .foregroundStyle(MapleTokens.textMuted)
            Text(label)
              .font(.system(size: 11))
              .foregroundStyle(MapleTokens.textMain)
            Spacer()
            if onAdd != nil {
              MuiIcon(name: "add", size: .xs)
                .font(.system(size: 10))
                .foregroundStyle(MapleTokens.textMuted)
            }
          }
          .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(onAdd == nil)
      }
      .padding(.leading, 10)
      .padding(.trailing, 10)
      .padding(.vertical, 4)

      if expanded {
        content()
      }
    }
  }
}
