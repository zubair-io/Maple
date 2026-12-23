import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

/// The folder head of the Transit 5.4 design (#6791): the folder's name in
/// big Light type and, on its line, the filter field, Select and More, with
/// what the folder holds under them. The filter's chips show only while
/// filtering.
struct BrowseHead: View {
  let model: BrowseHeaderModel
  let vm: BrowseViewModel
  let sessions: [AssetRef.ID: EditSession]
  let shown: [AssetRef]
  let width: CGFloat
  /// Nil leaves the filter out.
  let readMetadata: (@MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata)?
  let reload: (URL) -> Void
  let isInspecting: Binding<Bool>
  @State private var filter = BrowseFilterState()
  @State private var isMoreOpen = false
  @State private var afterMenu: (() -> Void)?
  @State private var namesNewFolder = false
  @FocusState private var isFieldFocused: Bool

  static let margin = TransitTokens.space[5]
  /// Under this the title sits above the controls, and days get a header bar.
  static let narrow: CGFloat = 600
  /// From here the filter field has room for its shortcut.
  static let roomy: CGFloat = 1000

  private var isNarrow: Bool { width > 0 && width < Self.narrow }
  private var isRoomy: Bool { width >= Self.roomy }
  private var filters: Bool {
    readMetadata != nil && (!vm.assets.isEmpty || vm.offersSearchScope)
  }

  var body: some View {
    let layout =
      isNarrow
      ? AnyLayout(VStackLayout(alignment: .leading, spacing: TransitTokens.space[1]))
      : AnyLayout(HStackLayout(alignment: .top, spacing: TransitTokens.space[3]))
    VStack(alignment: .leading, spacing: TransitTokens.space[1]) {
      layout {
        title
        if !isNarrow { Spacer(minLength: 0) }
        VStack(alignment: .trailing, spacing: 0) {
          controls
          Text(vm.summaryLine(shown: shown))
            .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
            .foregroundStyle(MuiTokens.textMuted)
            .lineLimit(1)
            .padding(.trailing, TransitTokens.space[1])
            .accessibilityIdentifier("browse-summary")
        }
        .frame(maxWidth: isNarrow ? .infinity : nil, alignment: .trailing)
        .fixedSize(horizontal: !isNarrow, vertical: false)
        .padding(.top, isNarrow ? 0 : TransitTokens.space[1])
      }
      if filters, let readMetadata {
        BrowseFilterChips(
          vm: vm, sessions: sessions, readMetadata: readMetadata, placeName: model.title,
          reload: reload, state: filter, isFieldFocused: isFieldFocused)
      }
    }
    .padding(.horizontal, Self.margin)
    .padding(.top, Self.topInset)
    .padding(.bottom, TransitTokens.space[3])
    .frame(maxWidth: .infinity, alignment: .leading)
    .background(MuiTokens.bg)
    .modifier(
      NewFolderPrompt(
        isPresented: $namesNewFolder, folder: vm.currentFolderURL, onCreate: model.onNewFolder)
    )
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("browse-header")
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
    let role = isNarrow ? TransitTokens.Typography.displayS : TransitTokens.Typography.display
    return Text(model.title)
      .font(MuiTokens.transitFont(role))
      .tracking(role.tracking * role.size)
      .foregroundStyle(MuiTokens.textMain)
      .lineLimit(2)
      .minimumScaleFactor(0.6)
      .fixedSize(horizontal: false, vertical: true)
      .accessibilityAddTraits(.isHeader)
      .accessibilityIdentifier("browse-title")
  }

  private var controls: some View {
    HStack(spacing: TransitTokens.space[0]) {
      if filters {
        BrowseFilterField(vm: vm, state: filter, isFocused: $isFieldFocused, showsKeys: isRoomy)
          .frame(width: isNarrow ? nil : isRoomy ? 200 : 116)
      }
      if let onSearch = model.onSearch {
        iconButton("search", label: "Search", id: "search-toggle", action: onSearch)
      }
      iconButton(
        "check_circle", label: vm.isSelecting ? "Stop selecting" : "Select",
        id: "multi-select-toggle", isOn: vm.isSelecting
      ) { vm.isSelecting ? vm.exitSelectMode() : vm.enterSelectMode() }
      iconButton("more_horiz", label: "More", id: "browse-more-menu", isOn: isMoreOpen) {
        isMoreOpen = true
      }
      .popover(isPresented: $isMoreOpen, arrowEdge: .bottom) {
        BrowseMoreMenu(
          vm: vm, model: model, isInspecting: isInspecting,
          nameNewFolder: { namesNewFolder = true },
          close: { action in
            afterMenu = action
            isMoreOpen = false
          }
        )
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
