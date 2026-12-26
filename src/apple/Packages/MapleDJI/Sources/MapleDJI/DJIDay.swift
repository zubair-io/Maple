import Foundation

/// One day's pictures, on the drone's own clock.
public struct DJIDay: Identifiable, Equatable, Sendable {
  /// "2026-03-09", or empty for pictures the drone gives no date.
  public let id: String
  public let date: Date?
  public let items: [DJIImportItem]
  public let count: DJICount

  init(id: String, items: [DJIImportItem]) {
    self.id = id
    self.items = items
    date = items.first?.captured
    count = DJICount(items)
  }

  /// `items` newest first, as `DJIDroneSession.contents` keeps them.
  public static func days(of items: [DJIImportItem]) -> [DJIDay] {
    let calendar = Calendar.drone
    let keyed = items.map { item in
      let parts = item.captured.map { calendar.dateComponents([.year, .month, .day], from: $0) }
      let key = parts.map {
        String(format: "%04d-%02d-%02d", $0.year ?? 0, $0.month ?? 0, $0.day ?? 0)
      }
      return (key: key ?? "", item: item)
    }
    return Dictionary(grouping: keyed, by: \.key)
      .map { DJIDay(id: $0.key, items: $0.value.map(\.item)) }
      .sorted { $0.id > $1.id }
  }

  /// "mon 9"
  public func name(locale: Locale = .current) -> String {
    guard let date else { return "No date" }
    return "\(Self.text(date, "EEE", locale).lowercased()) \(Self.text(date, "d", locale))"
  }

  /// "March", with its year when that is not this one.
  public func month(now: Date = Date(), locale: Locale = .current) -> String? {
    guard let date else { return nil }
    let calendar = Calendar.drone
    let isThisYear = calendar.component(.year, from: date) == calendar.component(.year, from: now)
    return Self.text(date, isThisYear ? "LLLL" : "LLLL yyyy", locale)
  }

  /// "28 Feb – 9 Mar"
  public static func range(of days: [DJIDay], locale: Locale = .current) -> String? {
    let dates = days.compactMap(\.date)
    guard let last = dates.first, let first = dates.last else { return nil }
    let ends = [first, last].map { text($0, "d MMM", locale) }
    return ends[0] == ends[1] ? ends[0] : ends.joined(separator: " – ")
  }

  private static func text(_ date: Date, _ format: String, _ locale: Locale) -> String {
    let formatter = DateFormatter()
    formatter.locale = locale
    formatter.timeZone = .gmt
    formatter.dateFormat = format
    return formatter.string(from: date)
  }
}

extension Calendar {
  fileprivate static var drone: Calendar {
    var calendar = Calendar(identifier: .gregorian)
    calendar.timeZone = .gmt
    return calendar
  }
}

public struct DJICount: Equatable, Sendable {
  public let photos: Int
  public let series: Int
  public let panoramas: Int
  public let videos: Int

  public init(_ items: [DJIImportItem]) {
    panoramas = items.count { $0.isPanorama }
    series = items.count { $0.isSeries }
    videos = items.count { $0.isVideo }
    photos = items.count - panoramas - series - videos
  }

  /// "4 photos, 1 series and 2 panoramas"
  public var text: String {
    let others = [
      series > 0 ? "\(series.formatted()) series" : nil,
      panoramas > 0 ? Self.plural(panoramas, "panorama") : nil,
      videos > 0 ? Self.plural(videos, "video") : nil,
    ].compactMap { $0 }
    let parts = photos > 0 || others.isEmpty ? [Self.plural(photos, "photo")] + others : others
    guard let last = parts.last, parts.count > 1 else { return parts[0] }
    return parts.dropLast().joined(separator: ", ") + " and " + last
  }

  public static func plural(_ count: Int, _ word: String) -> String {
    "\(count.formatted()) \(word)\(count == 1 ? "" : "s")"
  }
}
