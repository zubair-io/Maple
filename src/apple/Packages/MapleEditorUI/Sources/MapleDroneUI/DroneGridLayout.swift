import CoreGraphics
import MapleDJI
import MapleLibrary
import MapleUI

enum DroneTileState: Equatable {
  case open(isChosen: Bool, isUnfinished: Bool)
  case imported
  case waiting
  case leftOut
  case current(fraction: Double, original: Int, of: Int)
  case finished

  /// The small words on the picture: what it is, and where it stands.
  func tag(for item: DJIImportItem) -> String? {
    let kind = item.isPanorama ? "PANORAMA" : item.isSeries ? "SERIES" : nil
    let standing: String? =
      switch self {
      case .imported: "IN MAPLE"
      case .leftOut: "NOT COPIED"
      case .open(_, isUnfinished: true): "UNFINISHED"
      case .current(_, let original, let count) where kind != nil && count > 0:
        "\(original) OF \(count)"
      default: nil
      }
    let parts =
      item.isVideo
      ? ["VIDEO", standing ?? item.playingTime, standing == nil ? item.size : nil]
      : [kind, standing ?? item.shots?.formatted()]
    let words = parts.compactMap { $0 }
    return words.isEmpty ? nil : words.joined(separator: " · ")
  }

  var spoken: String {
    switch self {
    case .open(let isChosen, let isUnfinished):
      (isChosen ? "Chosen" : "Not chosen") + (isUnfinished ? ", unfinished" : "")
    case .imported: "Already in Maple"
    case .waiting: "Waiting"
    case .leftOut: "Not copied"
    case .current(_, let original, let count):
      count > 1 ? "Copying file \(original) of \(count)" : "Copying"
    case .finished: "Copied"
    }
  }
}

extension DJIImportItem {
  /// "Panorama", "Series", "Video" or "Photo"
  var kindName: String {
    isPanorama ? "Panorama" : isSeries ? "Series" : isVideo ? "Video" : "Photo"
  }

  /// "0:55", or "1:02:05"
  var playingTime: String? {
    seconds.map {
      Duration.seconds($0).formatted(
        .time(pattern: $0 < 3600 ? .minuteSecond : .hourMinuteSecond))
    }
  }

  var size: String? { bytes.map(DroneImportModel.size) }

  /// What VoiceOver says of it.
  var spokenName: String {
    let length = seconds.map {
      Duration.seconds($0).formatted(
        .units(allowed: [.hours, .minutes, .seconds], width: .wide))
    }
    let more = [
      length, isVideo ? size : nil, shots.map { DJICount.plural($0, "photo") },
    ]
    return (["\(kindName) \(name)"] + more.compactMap { $0 }).joined(separator: ", ")
  }
}

extension DJIDay {
  /// "March · 4 photos and 2 panoramas"
  var detail: String { month().map { "\($0) · \(count.text)" } ?? count.text }
}

enum DroneDayChoice: Equatable {
  case none, select, clear, allImported
}

/// One line down the grid. A day is either named on a line of its own or left
/// of its first line of photos.
struct DroneGridRow: Identifiable, Equatable {
  struct Tile: Identifiable, Equatable {
    let item: DJIImportItem
    let width: CGFloat
    var id: DJIImportItem.ID { item.id }
  }

  let id: String
  /// The day this row names, if it names one.
  let day: DJIDay?
  let tiles: [Tile]
  let height: CGFloat
  /// More of the same day follows, which a tall day label may stand beside.
  var hasMore = false
}

enum DroneGridLayout {
  struct Key: Equatable {
    let items: [DJIImportItem]
    let width: CGFloat
    let isPhone: Bool
  }

  static let gutter = TransitTokens.space[8] + TransitTokens.space[2]
  /// From this width on, days are named left of their photos.
  static let roomForGutter: CGFloat = 560

  static func hasGutter(width: CGFloat) -> Bool { width >= roomForGutter }
  static func gap(isPhone: Bool) -> CGFloat { isPhone ? TransitTokens.space[0] : 2 }

  /// A tile's shape is known before its preview is, so nothing moves when the
  /// preview arrives.
  static func aspect(of item: DJIImportItem) -> CGFloat {
    item.isPanorama ? 2 : item.isVideo ? 16 / 9 : 1.5
  }

  /// A last line short of the width by less than half a tile fills it, and a
  /// shorter one is as tall as the line over it, so its edge never falls just
  /// short.
  private static func lastHeight(
    of lines: [JustifiedLines.Line], aspects: [CGFloat], width: CGFloat, target: CGFloat,
    gap: CGFloat
  ) -> CGFloat {
    guard let last = lines.last, let lastAspect = aspects.last else { return target }
    let aspect = aspects[last.range].reduce(0, +)
    let room = width - gap * CGFloat(last.range.count - 1)
    let beside = lines.dropLast().last?.height ?? target
    let missing = room - aspect * beside
    return missing < lastAspect * beside / 2 ? room / aspect : beside
  }

  static func rows(for key: Key) -> [DroneGridRow] {
    guard key.width > 0 else { return [] }
    let hasGutter = hasGutter(width: key.width)
    let width = hasGutter ? key.width - gutter : key.width
    let target = TransitTokens.space[hasGutter ? 7 : 6] * 2
    return DJIDay.days(of: key.items).flatMap { day in
      let aspects = day.items.map(aspect)
      let gap = gap(isPhone: key.isPhone)
      let lines = JustifiedLines.split(aspects, width: width, target: target, gap: gap)
      let last = lastHeight(of: lines, aspects: aspects, width: width, target: target, gap: gap)
      let photos = lines.enumerated().map { index, line in
        let height = index == lines.count - 1 ? last : line.height
        return DroneGridRow(
          id: "\(day.id)#\(index)", day: hasGutter && index == 0 ? day : nil,
          tiles: line.range.map {
            DroneGridRow.Tile(item: day.items[$0], width: aspects[$0] * height)
          }, height: height, hasMore: index < lines.count - 1)
      }
      let heading = DroneGridRow(id: "\(day.id)#", day: day, tiles: [], height: 0)
      return hasGutter ? photos : [heading] + photos
    }
  }
}
