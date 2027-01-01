import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

/// The folder head of the Transit 5.4 design (#6791): the folder's name in
/// big Light type and, on its line, the filter field, Select and More, with
/// what the folder holds under them. The filter's chips show only while
/// filtering.
package struct BrowseHead: View {
  let model: BrowseHeaderModel
  @Environment(\.dynamicTypeSize) private var dynamicTypeSize
  let vm: BrowseViewModel
  let sessions: [AssetRef.ID: EditSession]
  let shown: [AssetRef]
  let width: CGFloat
  /// Nil leaves the filter out.
  let readMetadata: (@MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata)?
  let reload: (URL) -> Void
  /// Nil leaves Inspect out of More.
  let isInspecting: Binding<Bool>?
  var selectionRows: [BrowseMenuRow] = []
  @State private var filter = BrowseFilterState()
  @State private var isMoreOpen = false
  @State private var afterMenu: (() -> Void)?
  @State private var namesNewFolder = false
  @FocusState private var isFieldFocused: Bool

  package static let margin = TransitTokens.space[5]
  /// Under this the title sits above the controls, and days get a header bar.
  package static let narrow: CGFloat = 600
  /// From here the summary and the tools share a line with no name on it.
  static let oneRow: CGFloat = 440
  /// From here the filter field has room for its shortcut.
  static let roomy: CGFloat = 1000

  #if os(iOS)
    @Environment(\.verticalSizeClass) private var verticalSizeClass
    /// A phone on its side, too short for the big title.
    private var isShort: Bool { model.style == .phone && verticalSizeClass == .compact }
  #else
    private let isShort = false
  #endif

  private var isNarrow: Bool { width > 0 && width < Self.narrow }
  /// A phone on its side, or a folding one opened, has the pane's width.
  private var stacks: Bool { model.style == .phone && (width == 0 || isNarrow) }
  private var isOneRow: Bool {
    !model.showsTitle && !stacks && (width == 0 || width >= Self.oneRow)
  }
  /// Little space above and below: a phone's head, or one with no name in it.
  private var isLow: Bool { stacks || isShort || !model.showsTitle }
  private var isRoomy: Bool { width >= Self.roomy }
  private var filters: Bool {
    readMetadata != nil && (!vm.assets.isEmpty || vm.offersSearchScope)
  }

  package var body: some View {
    let style = model.style
    VStack(alignment: .leading, spacing: TransitTokens.space[1]) {
      if stacks {
        phoneHead
      } else if isOneRow {
        toolRow
      } else {
        paneHead.dynamicTypeSize(...(isShort ? .accessibility1 : .accessibility5))
      }
      if filters, let readMetadata {
        BrowseFilterChips(
          vm: vm, sessions: sessions, readMetadata: readMetadata, placeName: model.title,
          reload: reload, state: filter, isFieldFocused: isFieldFocused)
      }
    }
    .padding(.horizontal, style.margin)
    .padding(.top, isLow ? TransitTokens.space[2] : Self.topInset)
    .padding(.bottom, TransitTokens.space[isLow ? 1 : 3])
    .frame(maxWidth: .infinity, alignment: .leading)
    .background(MuiTokens.bg)
    .modifier(
      NewFolderPrompt(
        isPresented: $namesNewFolder, folder: vm.currentFolderURL, onCreate: model.onNewFolder)
    )
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("browse-header")
  }

  /// The title, the controls on a row of their own across the screen, and
  /// what the folder holds right under them. It stays put while the photos
  /// scroll, so large type is held to what leaves them room.
  private var phoneHead: some View {
    VStack(alignment: .leading, spacing: TransitTokens.space[1]) {
      if model.showsTitle { title }
      HStack(spacing: 0) {
        if !filters { Spacer(minLength: 0) }
        controls
      }
      .padding(.trailing, -TransitTokens.space[2])
      .dynamicTypeSize(...DynamicTypeSize.accessibility1)
      let line = phoneSummary
      if !line.isEmpty {
        summary(line)
          .dynamicTypeSize(...DynamicTypeSize.accessibility2)
      }
    }
  }

  /// An empty folder says so in numbers too.
  private var phoneSummary: String {
    let line = vm.summaryLine(shown: shown)
    let isEmptyFolder = vm.currentFolderURL != nil && !vm.isLoading && vm.loadError == nil
    return line.isEmpty && isEmptyFolder ? "0 photos" : line
  }

  private func summary(_ line: String) -> some View {
    Text(line)
      .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
      .foregroundStyle(MuiTokens.textMuted)
      .lineLimit(model.style == .phone ? 2 : 1)
      .accessibilityIdentifier("browse-summary")
  }

  /// Without the name, what the folder holds and the tools share one line.
  private var toolRow: some View {
    HStack(spacing: TransitTokens.space[3]) {
      summary(vm.summaryLine(shown: shown))
      Spacer(minLength: 0)
      controls
        .fixedSize(horizontal: true, vertical: false)
        .padding(.trailing, -TransitTokens.space[1])
    }
    .dynamicTypeSize(...DynamicTypeSize.accessibility2)
  }

  private var paneHead: some View {
    let layout =
      isNarrow
      ? AnyLayout(VStackLayout(alignment: .leading, spacing: TransitTokens.space[1]))
      : AnyLayout(HStackLayout(alignment: .top, spacing: TransitTokens.space[3]))
    return layout {
      if model.showsTitle { title }
      if !isNarrow { Spacer(minLength: 0) }
      VStack(alignment: .trailing, spacing: TransitTokens.space[2]) {
        controls
        summary(vm.summaryLine(shown: shown))
          .padding(.trailing, TransitTokens.space[2])
      }
      .frame(maxWidth: isNarrow ? .infinity : nil, alignment: .trailing)
      .fixedSize(horizontal: !isNarrow, vertical: false)
      .padding(.top, isNarrow ? 0 : TransitTokens.space[1])
    }
  }

  /// The Mac head reaches into the title bar, so it starts below the window's
  /// own buttons.
  private static var topInset: CGFloat {
    #if os(macOS)
      TransitTokens.space[5]
    #else
      TransitTokens.space[3]
    #endif
  }

  private var title: some View {
    let isPhone = model.style == .phone
    let role =
      isNarrow || stacks || isShort
      ? TransitTokens.Typography.displayS : TransitTokens.Typography.display
    return Text(model.title)
      .font(MuiTokens.transitFont(role, relativeTo: isPhone ? .largeTitle : .body))
      .tracking(role.tracking * role.size)
      .foregroundStyle(MuiTokens.textMain)
      .lineLimit(dynamicTypeSize.isAccessibilitySize ? 4 : 2)
      .minimumScaleFactor(0.6)
      .fixedSize(horizontal: false, vertical: true)
      .accessibilityAddTraits(.isHeader)
      .accessibilityIdentifier("browse-title")
  }

  private var controls: some View {
    HStack(spacing: TransitTokens.space[0]) {
      if filters {
        BrowseFilterField(vm: vm, state: filter, isFocused: $isFieldFocused, showsKeys: isRoomy)
          .frame(width: (isNarrow && !isOneRow) || stacks ? nil : isRoomy ? 200 : 116)
      }
      if let onSearch = model.onSearch {
        iconButton("search", label: "Search", id: "search-toggle", action: onSearch)
      }
      if let onImport = model.onImport, let folder = vm.currentFolderURL {
        iconButton("download", label: "Import", id: "browse-import") {
          isFieldFocused = false
          onImport(folder)
        }
      }
      iconButton(
        "check_circle", label: vm.isSelecting ? "Stop selecting" : "Select",
        id: "multi-select-toggle", isOn: vm.isSelecting
      ) {
        isFieldFocused = false
        vm.isSelecting ? vm.exitSelectMode() : vm.enterSelectMode()
      }
      iconButton("more_horiz", label: "More", id: "browse-more-menu", isOn: isMoreOpen) {
        isFieldFocused = false
        isMoreOpen = true
      }
      .popover(isPresented: $isMoreOpen, arrowEdge: .underAnchor) {
        BrowseMoreMenu(
          vm: vm, model: model, isInspecting: isInspecting, selectionRows: selectionRows,
          nameNewFolder: { namesNewFolder = true },
          close: { action in
            afterMenu = action
            isMoreOpen = false
          }
        )
        .presentationCompactAdaptation(.popover)
        .onDisappear {
          afterMenu?()
          afterMenu = nil
        }
      }
    }
  }

  private func iconButton(
    _ icon: String, label: String, id: String, isOn: Bool = false, action: @escaping () -> Void
  ) -> some View {
    Button(action: action) {
      MuiIcon(name: icon, size: .md, color: isOn ? MuiTokens.primary : MuiTokens.textMain)
        .frame(width: TransitTokens.target, height: TransitTokens.target)
        .background(
          RoundedRectangle(cornerRadius: TransitTokens.Radius.control)
            .fill(MuiTokens.primary.opacity(isOn ? 0.16 : 0))
        )
        .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel(label)
    .accessibilityAddTraits(isOn ? .isSelected : [])
    .accessibilityIdentifier(id)
  }
}

/// Asks for a new folder's name and hands it to the host.
private struct NewFolderPrompt: ViewModifier {
  @Binding var isPresented: Bool
  let folder: URL?
  let onCreate: ((URL, String) -> Void)?
  @State private var name = ""

  private var trimmed: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }
  private var isValid: Bool { FilenameValidation.isValidPathComponent(trimmed) }

  func body(content: Content) -> some View {
    content
      .alert("New Folder", isPresented: $isPresented) {
        TextField("Name", text: $name)
        Button("Create") {
          guard isValid, let folder else { return }
          onCreate?(folder, trimmed)
        }
        .disabled(!isValid)
        Button("Cancel", role: .cancel) {}
      } message: {
        Text(
          trimmed.isEmpty || isValid
            ? "Creates a new folder inside \(folder?.lastPathComponent ?? "this folder")."
            : FilenameValidation.invalidNameMessage)
      }
      .onChange(of: isPresented) { _, shown in
        if shown { name = "" }
      }
  }
}
