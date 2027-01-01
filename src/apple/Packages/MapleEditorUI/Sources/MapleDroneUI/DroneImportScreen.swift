import MapleLibraryUI
import MapleTheme
import MapleUI
import SwiftUI

/// The drone over the whole screen, with the way back to the folder it was
/// opened from along the foot.
public struct DroneImportScreen: View {
  private let model: DroneImportModel
  private let header: BrowseHeaderModel
  private let isPhone: Bool
  private let trail: [URL]

  /// `trail` is the folders down to the one the drone was opened from.
  public init(model: DroneImportModel, header: BrowseHeaderModel, isPhone: Bool, trail: [URL]) {
    self.model = model
    self.header = header
    self.isPhone = isPhone
    self.trail = trail
  }

  public var body: some View {
    VStack(spacing: 0) {
      DroneImportPanel(model: model, isPhone: isPhone)
        .clearsWindowButtons(!isPhone)
      BrowsePathLine(
        model: header, trail: trail, place: model.title,
        onNavigateFolder: model.hooks.onOpenFolder)
    }
    .background(MuiTokens.bg)
    .accessibilityElement(children: .contain)
    .accessibilityAction(.escape) { model.hooks.onClose() }
  }
}
