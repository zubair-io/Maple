import MapleDJI
import MapleLibraryUI
import MapleTheme
import MapleUI
import SwiftUI

/// One line of the drone's photos, or a day's name over them.
struct DroneGridLine: View {
  let model: DroneImportModel
  let row: DroneGridRow
  let hasGutter: Bool
  let isPhone: Bool

  var body: some View {
    if row.tiles.isEmpty {
      if let day = row.day { DroneDayHeading(model: model, day: day) }
    } else {
      HStack(alignment: .top, spacing: 0) {
        if hasGutter {
          Group {
            if let day = row.day { DroneDayLabel(model: model, day: day) } else { Color.clear }
          }
          .frame(width: DroneGridLayout.gutter, alignment: .topLeading)
          .frame(height: row.day == nil ? 1 : nil)
        }
        HStack(spacing: DroneGridLayout.gap(isPhone: isPhone)) {
          ForEach(row.tiles) { tile in
            DroneTile(
              model: model, item: tile.item, state: model.tile(for: tile.item),
              isPhone: isPhone
            )
            .frame(width: tile.width, height: row.height)
          }
        }
      }
      .frame(height: row.hasMore ? row.height : nil, alignment: .top)
      .padding(.top, hasGutter && row.day != nil ? TransitTokens.space[4] : 0)
      .frame(maxWidth: .infinity, alignment: .leading)
    }
  }
}

/// "mon 9" over what the day holds, left of its photos.
private struct DroneDayLabel: View {
  let model: DroneImportModel
  let day: DJIDay

  var body: some View {
    VStack(alignment: .leading, spacing: TransitTokens.space[0]) {
      DroneDayName(day: day)
      if let month = day.month() { DroneDayFact(text: month) }
      DroneDayFact(text: day.count.text)
      DroneDayLink(model: model, day: day)
    }
    .padding(.trailing, TransitTokens.space[2])
    .fixedSize(horizontal: false, vertical: true)
    .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
  }
}

/// The day's name and what it holds on one line over its photos.
private struct DroneDayHeading: View {
  let model: DroneImportModel
  let day: DJIDay

  var body: some View {
    ViewThatFits(in: .horizontal) {
      HStack(alignment: .firstTextBaseline, spacing: TransitTokens.space[2]) {
        DroneDayName(day: day)
        DroneDayFact(text: day.detail).fixedSize()
        Spacer(minLength: TransitTokens.space[2])
        DroneDayLink(model: model, day: day)
      }
      VStack(alignment: .leading, spacing: 0) {
        HStack(alignment: .firstTextBaseline, spacing: TransitTokens.space[2]) {
          DroneDayName(day: day)
          DroneDayFact(text: day.detail)
        }
        DroneDayLink(model: model, day: day)
          .frame(maxWidth: .infinity, alignment: .trailing)
      }
    }
    .padding(.top, TransitTokens.space[4])
    .padding(.bottom, TransitTokens.space[1])
  }
}

private struct DroneDayName: View {
  let day: DJIDay

  var body: some View {
    let role = TransitTokens.Typography.title
    Text(day.name())
      .font(MuiTokens.transitFont(role, relativeTo: .title))
      .tracking(role.tracking * role.size)
      .foregroundStyle(MuiTokens.textMain)
      .lineLimit(1)
      .fixedSize()
      .accessibilityAddTraits(.isHeader)
  }
}

private struct DroneDayFact: View {
  let text: String

  var body: some View {
    Text(text)
      .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
      .foregroundStyle(MuiTokens.textMuted)
  }
}

private struct DroneDayLink: View {
  let model: DroneImportModel
  let day: DJIDay

  var body: some View {
    switch model.choice(in: day) {
    case .none: EmptyView()
    case .allImported:
      DroneDayFact(text: "All in Maple").frame(minHeight: TransitTokens.target)
    case .select:
      DroneLink(title: "Select day", id: "drone-select-day") { model.choose(day, isChosen: true) }
        .accessibilityLabel("Select \(day.name()), \(day.count.text)")
    case .clear:
      DroneLink(title: "Clear day", id: "drone-clear-day") { model.choose(day, isChosen: false) }
        .accessibilityLabel("Clear \(day.name())")
    }
  }
}

struct DroneTile: View {
  let model: DroneImportModel
  let item: DJIImportItem
  let state: DroneTileState
  let isPhone: Bool
  @State private var picture: CGImage?

  private struct Request: Equatable {
    let id: DJIImportItem.ID
    let canRead: Bool
    /// More may be known now.
    let picturesRead: Int
  }

  private var isOpen: Bool {
    if case .open = state { return true }
    return false
  }

  private var isDimmed: Bool { state == .imported || state == .waiting }

  var body: some View {
    Button {
      model.session.toggle(item)
    } label: {
      MuiTokens.surfaceHover
        .overlay { face.opacity(isDimmed ? TransitTokens.ink4 : 1) }
        .overlay(alignment: isPhone ? .bottomTrailing : .bottomLeading) { tag }
        .overlay(alignment: .topLeading) { mark }
        .clipped()
        .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .allowsHitTesting(isOpen)
    .task(
      id: Request(
        id: item.id, canRead: model.session.phase == .browsing,
        picturesRead: model.session.picturesRead)
    ) {
      guard picture == nil else { return }
      picture = await model.picture(of: item)
    }
    .accessibilityElement(children: .ignore)
    .accessibilityLabel(item.spokenName)
    .accessibilityValue(state.spoken)
    .accessibilityAddTraits(isOpen ? .isButton : [])
    .accessibilityAddTraits(isChosen ? .isSelected : [])
    .accessibilityAction { if isOpen { model.session.toggle(item) } }
    .accessibilityIdentifier("drone-tile-\(item.name)")
  }

  private var isChosen: Bool {
    if case .open(isChosen: true, _) = state { return true }
    return false
  }

  @ViewBuilder private var face: some View {
    if let picture {
      Image(decorative: picture, scale: 1)
        .resizable()
        .scaledToFill()
    } else {
      Text(item.name)
        .font(MuiTokens.transitFont(TransitTokens.Typography.value))
        .foregroundStyle(MuiTokens.textMuted)
        .lineLimit(2)
        .truncationMode(.middle)
        .multilineTextAlignment(.center)
        .minimumScaleFactor(0.7)
        .padding(TransitTokens.space[1])
        .dynamicTypeSize(...DynamicTypeSize.xLarge)
    }
  }

  @ViewBuilder private var mark: some View {
    switch state {
    case .open(let isChosen, _): PhoneSelectMark(isChecked: isChosen)
    case .finished:
      Circle().fill(MuiTokens.successText)
        .overlay { MuiIcon(name: "check", size: .sm, color: MuiTokens.bg) }
        .frame(width: PhoneSelectMark.size, height: PhoneSelectMark.size)
        .padding(TransitTokens.space[1])
    case .current(let fraction, _, _):
      Rectangle().fill(MuiTokens.active)
        .frame(height: 3)
        .scaleEffect(x: min(max(fraction, 0), 1), anchor: .leading)
    case .imported, .waiting, .leftOut: EmptyView()
    }
  }

  @ViewBuilder private var tag: some View {
    if let words = state.tag(for: item) {
      Text(words)
        .font(MuiTokens.transitFont(TransitTokens.Typography.value))
        .foregroundStyle(MuiTokens.overPhotoInk)
        .lineLimit(1)
        .minimumScaleFactor(0.6)
        .padding(.horizontal, TransitTokens.space[1])
        .padding(.vertical, 2)
        .background(MuiTokens.overPhotoPlate)
        .padding(TransitTokens.space[0])
        .dynamicTypeSize(...DynamicTypeSize.large)
    }
  }
}
