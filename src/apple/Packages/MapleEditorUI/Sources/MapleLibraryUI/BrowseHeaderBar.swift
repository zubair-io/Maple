import MapleLibrary
import MapleCanvasUI
import MapleTheme
import MapleUI
import SwiftUI

/// What the iPad Browse header shows and does (#5435). Built by `AppShell`,
/// which owns the sidebar visibility and Settings state.
public struct BrowseHeaderModel {
  let title: String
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

  public init(
    title: String,
    displayMode: Binding<GridDisplayMode>?,
    onBack: (() -> Void)?,
    isSidebarVisible: Bool,
    onSearch: (() -> Void)? = nil,
    onSettings: (() -> Void)?,
    onToggleSidebar: (() -> Void)?
  ) {
    self.title = title
    self.displayMode = displayMode
    self.onBack = onBack
    self.isSidebarVisible = isSidebarVisible
    self.onSearch = onSearch
    self.onSettings = onSettings
    self.onToggleSidebar = onToggleSidebar
  }

  /// Whether the trailing group has any button to show, so an empty glass
  /// capsule is never drawn.
  func hasTrailingControls(selectable: Bool) -> Bool {
    displayMode != nil || selectable || onSearch != nil || onSettings != nil
  }
}

/// The iPad Browse header: the sidebar toggle, the back button, the page
/// name with the grid filters, and the browse controls float on one row over
/// the content in the photo header's glass, replacing the navigation bar and
/// its title band.
struct BrowseHeaderBar<Filters: View>: View {
  let model: BrowseHeaderModel
  /// The folder grid's model, for its selection toggle; nil over a screen
  /// that has no selection.
  let vm: BrowseViewModel?
  @ViewBuilder let filters: () -> Filters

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

      HStack(spacing: 12) {
        Text(model.title)
          .font(.system(size: 16, weight: .medium))
          .lineLimit(1)
          .truncationMode(.middle)
          .layoutPriority(1)
          .accessibilityAddTraits(.isHeader)
          .accessibilityIdentifier("browse-title")
        filters()
      }
      .padding(.leading, 16)
      .padding(.trailing, 4)
      .frame(maxWidth: .infinity, alignment: .leading)
      .frame(height: 44)
      .modifier(PhotoHeaderGlass())

      if model.hasTrailingControls(selectable: vm != nil) {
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
    if let vm {
      iconButton(
        icon: vm.isSelecting ? "check" : "check_box",
        label: vm.isSelecting
          ? "Exit selection mode" : "Enter multi-select mode to choose images for panorama merge",
        id: "multi-select-toggle"
      ) { vm.isSelecting ? vm.exitSelectMode() : vm.enterSelectMode() }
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
          BrowseHeaderBar(model: header, vm: nil) { EmptyView() }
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
