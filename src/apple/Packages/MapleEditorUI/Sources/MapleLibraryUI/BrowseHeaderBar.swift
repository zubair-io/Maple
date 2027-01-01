import MapleCanvasUI
import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

/// What the Browse head and path line show and do (#5435, #6791). Built by
/// `AppShell`, which owns the sidebar visibility and Settings state.
public struct BrowseHeaderModel {
  /// `phone` stacks the head, starts photos small, and keeps the path line to
  /// one short line; `pane` is the Mac's and iPad's.
  public enum Style: Sendable {
    case pane, phone
  }

  public let title: String
  let style: Style
  /// The grid's fill or fit toggle; nil for a screen with no grid.
  let displayMode: Binding<GridDisplayMode>?
  /// Opens the parent folder; nil at a source's root.
  let onBack: (() -> Void)?
  let isSidebarVisible: Bool
  /// Opens the host's search; nil leaves the button out.
  let onSearch: (() -> Void)?
  /// Opens the host's Settings; nil leaves the button out.
  let onSettings: (() -> Void)?
  /// Shows or hides the sidebar; nil leaves the button out, for a host that
  /// opens its navigation some other way.
  let onToggleSidebar: (() -> Void)?
  /// Asks for a folder to add to the library; nil leaves More's row out.
  let onAddFolder: (() -> Void)?
  /// Makes a folder of the given name inside the open one; nil leaves
  /// More's row out.
  let onNewFolder: ((URL, String) -> Void)?
  /// Opens the host's import, which copies photos into the given folder; nil
  /// leaves the button out.
  let onImport: ((URL) -> Void)?
  /// Goes back to a folder above the open one; nil opens it as any folder.
  public let onOpenAncestor: ((URL) -> Void)?
  /// Draws the path line along the foot; false for a host that shows where
  /// you are itself.
  let showsPathLine: Bool
  /// Names the folder in the head over its grid; false leaves one short row
  /// of tools, for a host that names the folder itself.
  let showsTitle: Bool
  /// Keeps the pane's head where a split view has room for one column, for a
  /// host whose `onToggleSidebar` opens the sidebar there.
  let showsInCompact: Bool

  public init(
    title: String,
    style: Style = .pane,
    displayMode: Binding<GridDisplayMode>?,
    onBack: (() -> Void)?,
    isSidebarVisible: Bool,
    onSearch: (() -> Void)? = nil,
    onSettings: (() -> Void)?,
    onToggleSidebar: (() -> Void)?,
    onAddFolder: (() -> Void)? = nil,
    onNewFolder: ((URL, String) -> Void)? = nil,
    onImport: ((URL) -> Void)? = nil,
    onOpenAncestor: ((URL) -> Void)? = nil,
    showsPathLine: Bool = true,
    showsTitle: Bool = true,
    showsInCompact: Bool = false
  ) {
    self.title = title
    self.style = style
    self.displayMode = displayMode
    self.onBack = onBack
    self.isSidebarVisible = isSidebarVisible
    self.onSearch = onSearch
    self.onSettings = onSettings
    self.onToggleSidebar = onToggleSidebar
    self.onAddFolder = onAddFolder
    self.onNewFolder = onNewFolder
    self.onImport = onImport
    self.onOpenAncestor = onOpenAncestor
    self.showsPathLine = showsPathLine
    self.showsTitle = showsTitle
    self.showsInCompact = showsInCompact
  }

  /// Whether the folder's own head stands in for the navigation bar.
  func replacesNavigationBar(isCompact: Bool) -> Bool {
    !isCompact || style == .phone || showsInCompact
  }

  /// Whether the trailing group has any button to show, so an empty glass
  /// capsule is never drawn.
  var hasTrailingControls: Bool {
    displayMode != nil || onSearch != nil || onSettings != nil
  }
}

extension BrowseHeaderModel.Style {
  /// The space either side of everything on the folder screen.
  package var margin: CGFloat {
    self == .phone ? TransitTokens.space[3] + TransitTokens.space[0] : BrowseHead.margin
  }
}

extension EnvironmentValues {
  /// How the folder screen around a view is laid out.
  @Entry var browseStyle: BrowseHeaderModel.Style = .pane
}

/// The iPad header over a host's own screen: the sidebar toggle, the back
/// button, the page name and the controls float on one row over the content
/// in the photo header's glass, replacing the navigation bar.
struct BrowseHeaderBar: View {
  let model: BrowseHeaderModel

  var body: some View {
    glassContainer
      .padding(.horizontal, 12)
      .padding(.top, 8)
      .padding(.bottom, 4)
      .accessibilityElement(children: .contain)
      .accessibilityIdentifier("browse-header")
  }

  @ViewBuilder private var glassContainer: some View {
    if #available(iOS 26.0, macOS 26.0, *) {
      GlassEffectContainer(spacing: 12) { controls }
    } else {
      controls
    }
  }

  private var controls: some View {
    HStack(spacing: 12) {
      if let onToggleSidebar = model.onToggleSidebar {
        iconButton(
          icon: "side_navigation",
          label: model.isSidebarVisible ? "Hide sidebar" : "Show sidebar",
          id: "browse-sidebar-toggle", action: onToggleSidebar
        )
        .frame(width: 44, height: 44)
        .modifier(PhotoHeaderGlass())
        .fixedSize()
      }

      if let onBack = model.onBack {
        iconButton(icon: "chevron_left", label: "Back", id: "browse-back", action: onBack)
          .frame(width: 44, height: 44)
          .modifier(PhotoHeaderGlass())
          .fixedSize()
      }

      Text(model.title)
        .font(.system(size: 16, weight: .medium))
        .lineLimit(1)
        .truncationMode(.middle)
        .accessibilityAddTraits(.isHeader)
        .accessibilityIdentifier("browse-title")
        .padding(.leading, 16)
        .padding(.trailing, 4)
        .frame(maxWidth: .infinity, alignment: .leading)
        .frame(height: 44)
        .modifier(PhotoHeaderGlass())

      if model.hasTrailingControls {
        HStack(spacing: 4) { trailingControls }
          .padding(.horizontal, 4)
          .frame(height: 44)
          .modifier(PhotoHeaderGlass())
          .fixedSize()
      }
    }
    .foregroundStyle(ProTokens.text)
  }

  @ViewBuilder private var trailingControls: some View {
    if let mode = model.displayMode {
      iconButton(
        icon: mode.wrappedValue.toggleIconName,
        label: mode.wrappedValue.toggleAccessibilityLabel,
        id: "browse-grid-display-mode-toggle"
      ) { mode.wrappedValue = mode.wrappedValue.toggled }
    }
    if let onSearch = model.onSearch {
      iconButton(icon: "search", label: "Search", id: "search-toggle", action: onSearch)
    }
    if let onSettings = model.onSettings {
      iconButton(icon: "settings", label: "Settings", id: "settings-button", action: onSettings)
    }
  }

  private func iconButton(
    icon: String, label: String, id: String, action: @escaping () -> Void
  ) -> some View {
    Button(action: action) {
      MuiIcon(name: icon, size: .sm)
        .foregroundStyle(MapleTokens.textMuted)
        .frame(width: 44, height: 44)
        .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel(label)
    .accessibilityIdentifier(id)
  }
}

/// Floats the iPad Browse header over a screen of the host's own that has no
/// folder grid (a timeline, a map), in place of the navigation bar, so the
/// sidebar toggle, the title and Settings stay where they are over the grid.
/// It shows under the same conditions as over the grid: regular width, not
/// the phone layout; on the Mac it does nothing.
struct FloatingBrowseHeader: ViewModifier {
  let model: BrowseHeaderModel?
  #if os(iOS)
    @Environment(\.horizontalSizeClass) private var horizontalSizeClass
  #endif
  @Environment(\.mapleLayout) private var layout

  private var activeModel: BrowseHeaderModel? {
    #if os(iOS)
      Self.shows(isRegularWidth: horizontalSizeClass == .regular, layout: layout) ? model : nil
    #else
      nil
    #endif
  }

  /// On iOS the header floats at regular width outside the phone layout.
  static func shows(isRegularWidth: Bool, layout: MapleLayout) -> Bool {
    isRegularWidth && layout != .phone
  }

  func body(content: Content) -> some View {
    let header = activeModel
    content
      .safeAreaInset(edge: .top, spacing: 0) {
        if let header {
          BrowseHeaderBar(model: header)
        }
      }
      #if os(iOS)
        .toolbar(header != nil ? .hidden : .automatic, for: .navigationBar)
      #endif
  }
}

extension View {
  public func floatingBrowseHeader(_ model: BrowseHeaderModel?) -> some View {
    modifier(FloatingBrowseHeader(model: model))
  }
}
