import MapleLibraryUI
import MapleTheme
import MapleUI
import SwiftUI

/// What is chosen, whether it fits, where it goes, and the one button that
/// copies it.
struct DroneImportBar: View {
  let model: DroneImportModel
  let bar: DroneImportModel.Bar
  let isWide: Bool
  /// A folder name this short always has room beside the button.
  private static let wholeName = 20

  var body: some View {
    let layout =
      isWide
      ? AnyLayout(HStackLayout(spacing: TransitTokens.space[4]))
      : AnyLayout(VStackLayout(alignment: .leading, spacing: TransitTokens.space[1]))
    Group {
      if let count = bar.count {
        layout {
          VStack(alignment: .leading, spacing: 2) {
            Text(count)
              .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
              .fontWeight(.bold)
              .foregroundStyle(MuiTokens.textMain)
              .accessibilityIdentifier("drone-chosen-count")
            HStack(alignment: .firstTextBaseline, spacing: TransitTokens.space[0]) {
              if bar.isShort {
                MuiIcon(name: "warning", size: .xs, color: MuiTokens.textMain)
                  .accessibilityHidden(true)
              }
              Text(bar.size)
                .font(MuiTokens.transitFont(TransitTokens.Typography.value))
                .foregroundStyle(bar.isShort ? MuiTokens.textMain : MuiTokens.textMuted)
                .fixedSize(horizontal: false, vertical: true)
            }
            .accessibilityIdentifier("drone-chosen-size")
          }
          HStack(spacing: TransitTokens.space[3]) {
            destination
            if !isWide { Spacer(minLength: 0) }
            BrowsePill("Import", isFilled: true, id: "drone-import") { model.importChosen() }
              .disabled(!bar.canImport)
          }
        }
      } else {
        Text(
          model.hasNewToChoose ? "Tap one, a day, or Select all new." : "All of these are in Maple."
        )
        .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
        .foregroundStyle(MuiTokens.textMuted)
        .frame(minHeight: TransitTokens.target)
      }
    }
    .padding(.horizontal, TransitTokens.space[3])
    .padding(.vertical, TransitTokens.space[2])
    .frame(maxWidth: isWide ? nil : .infinity, alignment: .leading)
    .background { FloatingBarPlate() }
    .dynamicTypeSize(...DynamicTypeSize.accessibility1)
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("drone-bar")
  }

  private var destination: some View {
    let name = model.destination.name
    return HStack(spacing: TransitTokens.space[0]) {
      Text("to").foregroundStyle(MuiTokens.textMuted)
      if let change = model.hooks.onChangeDestination {
        Button(action: change) {
          Text(name)
            .underline()
            .foregroundStyle(MuiTokens.textMain)
            .lineLimit(1)
            .truncationMode(.middle)
            .fixedSize(horizontal: name.count <= Self.wholeName, vertical: false)
            .frame(minWidth: TransitTokens.target, minHeight: TransitTokens.target)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Copy to \(name). Change folder")
        .accessibilityIdentifier("drone-destination")
      } else {
        Text(name).foregroundStyle(MuiTokens.textMain).lineLimit(1)
      }
    }
    .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
  }
}
