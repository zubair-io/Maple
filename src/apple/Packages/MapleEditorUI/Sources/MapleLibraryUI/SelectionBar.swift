import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

/// What a bar floating over photos stands on.
package struct FloatingBarPlate: View {
  package init() {}

  package var body: some View {
    RoundedRectangle(cornerRadius: TransitTokens.space[0])
      .fill(MuiTokens.surfaceHover)
      .strokeBorder(MuiTokens.borderHi, lineWidth: 1)
      .shadow(
        color: MuiTokens.overPhotoPlate, radius: TransitTokens.space[3], y: TransitTokens.space[2]
      )
  }
}

/// The bar that floats over the grid while selecting (#6806): how many photos
/// are checked, rate, flag, Move to, Merge Panorama, export and Done. Everything
/// else is in More.
struct SelectionBar: View {
  let actions: SelectionActions
  /// Under a head, its More holds the other actions; without one the bar
  /// carries them itself.
  var showsMore = false
  @Environment(\.browseStyle) private var style
  @State private var width: CGFloat = 0
  @State private var failure: String?

  private static let starChoices = [5, 4, 3, 2, 1]
  static let height: CGFloat = 56
  private static let inset = TransitTokens.space[3]
  /// What the grid leaves clear under its last row while selecting.
  static let clearance = height + 2 * inset

  /// How much the bar spells out, from the roomiest down.
  private enum Detail { case words, icons, bareCount, withoutMove }

  var body: some View {
    ViewThatFits(in: .horizontal) {
      if width >= BrowseHead.narrow { controls(.words) }
      controls(.icons)
      controls(.bareCount)
      controls(.withoutMove)
    }
    .buttonStyle(.plain)
    .padding(.leading, TransitTokens.space[3])
    .padding(.trailing, TransitTokens.space[0])
    .frame(minHeight: Self.height)
    .background { FloatingBarPlate() }
    .dynamicTypeSize(...DynamicTypeSize.accessibility1)
    .padding(.horizontal, style.margin)
    .padding(.bottom, Self.inset)
    .frame(maxWidth: .infinity)
    .onGeometryChange(for: CGFloat.self) {
      $0.size.width
    } action: {
      width = $0
    }
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("selection-bar")
    .alert(
      "Some photos were not changed",
      isPresented: .init(get: { failure != nil }, set: { _ in failure = nil })
    ) {
      Button("OK", role: .cancel) {}
    } message: {
      Text(failure ?? "")
    }
  }

  private func controls(_ detail: Detail) -> some View {
    let isTight = detail == .bareCount || detail == .withoutMove
    return HStack(spacing: isTight ? 0 : TransitTokens.space[0]) {
      Text(isTight ? "\(actions.selected.count)" : actions.countLabel)
        .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
        .fontWeight(.bold)
        .foregroundStyle(MuiTokens.textMain)
        .monospacedDigit()
        .lineLimit(1)
        .minimumScaleFactor(0.7)
        .padding(.trailing, TransitTokens.space[2])
        .accessibilityLabel(actions.countLabel)
        .accessibilityIdentifier("selection-count")
      if width < BrowseHead.narrow { Spacer(minLength: 0) }
      if actions.onEditCulling != nil {
        menu("star", label: "Rate", id: "selection-rate") {
          ForEach(Self.starChoices, id: \.self) { stars in
            Button(stars == 1 ? "1 star" : "\(stars) stars") { cull { $0.stars = stars } }
          }
          Button("No rating") { cull { $0.stars = 0 } }
        }
        menu("flag", label: "Flag", id: "selection-flag") {
          Button("Pick") { cull { $0.flag = .pick } }
          Button("Reject") { cull { $0.flag = .reject } }
          Button("No flag") { cull { $0.flag = .none } }
        }
      }
      if let onMove = actions.onMove, detail != .withoutMove {
        Button {
          onMove(actions.selected.map(\.id))
        } label: {
          if detail == .words {
            word("Move to", isEnabled: actions.canRenameOrMove)
          } else {
            mark("drive_file_move", isEnabled: actions.canRenameOrMove)
          }
        }
        .disabled(!actions.canRenameOrMove)
        .help("Move to")
        .accessibilityLabel("Move to")
        .accessibilityIdentifier("selection-move")
      }
      if let onMergePanorama = actions.onMergePanorama {
        Button(action: onMergePanorama) {
          if detail == .words {
            word("Merge Panorama", isEnabled: actions.canMergePanorama)
          } else {
            mark("panorama_horizontal", isEnabled: actions.canMergePanorama)
          }
        }
        .disabled(!actions.canMergePanorama)
        .help("Merge Panorama")
        .accessibilityLabel("Merge Panorama")
        .accessibilityIdentifier("selection-panorama")
      }
      if let onExport = actions.onExport {
        Button {
          onExport(actions.selected)
        } label: {
          mark("ios_share", isEnabled: actions.canExport)
        }
        .disabled(!actions.canExport)
        .accessibilityLabel("Export")
        .accessibilityIdentifier("selection-export")
      }
      if showsMore {
        menu("more_horiz", label: "More", id: "selection-more", needsSelection: false) {
          ForEach(actions.rows) { row in
            Button(row.name, action: row.action)
              .disabled(!row.isEnabled)
              .accessibilityIdentifier("browse-view-\(row.id)")
          }
        }
      }
      Button {
        actions.vm.exitSelectMode()
      } label: {
        word("Done", isEnabled: true)
      }
      .accessibilityLabel("Done selecting")
      .accessibilityIdentifier("selection-done")
    }
  }

  private func cull(_ edit: @escaping (inout CullingState) -> Void) {
    let photos = actions.selected
    Task {
      let failed = await actions.onEditCulling?(photos, edit) ?? 0
      guard failed > 0 else { return }
      failure =
        "\(failed) of \(photos.count) could not be saved. Their folder or library may be read-only or offline."
    }
  }

  private func menu(
    _ icon: String, label: String, id: String, needsSelection: Bool = true,
    @ViewBuilder items: () -> some View
  ) -> some View {
    let isEnabled = !needsSelection || !actions.selected.isEmpty
    return Menu(content: items) { mark(icon, isEnabled: isEnabled) }
      .menuStyle(.button)
      .menuIndicator(.hidden)
      .fixedSize()
      .disabled(!isEnabled)
      .accessibilityLabel(label)
      .accessibilityIdentifier(id)
  }

  private func word(_ text: String, isEnabled: Bool) -> some View {
    Text(text)
      .font(MuiTokens.transitFont(TransitTokens.Typography.label))
      .foregroundStyle(MuiTokens.textMain.opacity(isEnabled ? 1 : TransitTokens.ink4))
      .lineLimit(1)
      .fixedSize()
      .padding(.horizontal, TransitTokens.space[2])
      .frame(minWidth: TransitTokens.target, minHeight: TransitTokens.target)
      .contentShape(Rectangle())
  }

  private func mark(_ icon: String, isEnabled: Bool) -> some View {
    MuiIcon(
      name: icon, size: .md,
      color: MuiTokens.textMain.opacity(isEnabled ? 1 : TransitTokens.ink4)
    )
    .frame(width: TransitTokens.target, height: TransitTokens.target)
    .contentShape(Rectangle())
  }
}
