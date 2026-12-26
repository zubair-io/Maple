import MapleLibraryUI
import MapleTheme
import MapleUI
import SwiftUI

/// The folder and, when there is one, the drone opened from it: the folder
/// steps back to a narrow panel and the drone takes the rest. Where there is
/// no room for both the drone has the screen. An iPad's folder keeps its place in
/// the view tree throughout, so it stays where it was scrolled to; a phone has
/// its own folder screen underneath.
public struct DroneImportPanels<Folder: View>: View {
  private let model: DroneImportModel?
  private let header: BrowseHeaderModel
  private let isPhone: Bool
  private let trail: [URL]
  private let folder: Folder
  @State private var width: CGFloat = 0

  /// `trail` is the folders down to the one the drone was opened from.
  public init(
    model: DroneImportModel?, header: BrowseHeaderModel, isPhone: Bool, trail: [URL],
    @ViewBuilder folder: () -> Folder
  ) {
    self.model = model
    self.header = header
    self.isPhone = isPhone
    self.trail = trail
    self.folder = folder()
  }

  private var folderWidth: CGFloat? {
    guard model != nil else { return nil }
    guard width >= BrowseHead.narrow else { return 0 }
    return isPhone ? width / 3 : min(max(width * 0.27, 221), 320)
  }

  public var body: some View {
    let isIdle = model != nil
    VStack(spacing: 0) {
      HStack(spacing: 0) {
        if folderWidth != 0 || !isPhone {
          folder
            .environment(\.isBrowseIdle, isIdle)
            .allowsHitTesting(!isIdle)
            .accessibilityHidden(isIdle)
            .frame(width: folderWidth == 0 && width > 0 ? width : folderWidth)
            .frame(width: folderWidth, alignment: .leading)
            .clipped()
            .background(isIdle ? MuiTokens.sidebar : MuiTokens.bg)
            .overlay {
              if let model, let open = trail.last {
                Button {
                  model.hooks.onOpenFolder(open)
                } label: {
                  Color.clear.contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Back to \(open.lastPathComponent)")
                .accessibilityIdentifier("drone-idle-folder")
              }
            }
        }
        if let model {
          if folderWidth != 0 { Rectangle().fill(MuiTokens.border).frame(width: 1) }
          DroneImportPanel(model: model, isPhone: isPhone)
        }
      }
      if let model {
        BrowsePathLine(
          model: header, trail: trail, place: model.title,
          onNavigateFolder: model.hooks.onOpenFolder)
      }
    }
    .background(MuiTokens.bg)
    .onGeometryChange(for: CGFloat.self) {
      $0.size.width
    } action: {
      width = $0
    }
  }
}
