import CoreGraphics
import Foundation

/// One column of the Mac List (#6743). The model is pure data: it knows
/// its heading, what it sorts by, how much room it needs, and the order
/// columns drop as the List narrows, but it reads no file and no EXIF.
/// Row values come from `BrowseListRow`, filled off the draw path.
public enum BrowseColumn: String, CaseIterable, Codable, Hashable, Sendable {
  case name
  case kind
  case about
  case changed
  case rating
  case flag
  case label
  case camera
  case lens
  case iso
  case aperture
  case shutter
  case size
  case taken

  /// The columns the List showed before #6743. Folders with no saved
  /// column choice keep exactly this set, in this order.
  public static let defaults: [BrowseColumn] = [.name, .kind, .about, .changed]

  /// Name and About stay visible longest when the List narrows.
  public var isPinned: Bool { self == .name || self == .about }

  /// The heading, as the sticky header shows it.
  public var title: String {
    switch self {
    case .name: "Name"
    case .kind: "Kind"
    case .about: "About"
    case .changed: "Changed"
    case .rating: "Rating"
    case .flag: "Flag"
    case .label: "Label"
    case .camera: "Camera"
    case .lens: "Lens"
    case .iso: "ISO"
    case .aperture: "Aperture"
    case .shutter: "Shutter"
    case .size: "Size"
    case .taken: "Taken"
    }
  }

  /// The arrangement sort a heading offers, or `nil` when it does not sort.
  public var sort: BrowseArrangement.Sort? {
    switch self {
    case .name: .name
    case .about, .rating: .rating
    case .changed: .changed
    case .taken: .captured
    default: nil
    }
  }

  /// Columns whose values must be prefetched into a cache before drawing,
  /// never read synchronously in a row. Camera, lens and the exposure
  /// facts come from EXIF; Size and Taken come from listing file facts.
  public var needsPrefetchedFacts: Bool {
    switch self {
    case .camera, .lens, .iso, .aperture, .shutter, .size, .taken: true
    default: false
    }
  }

  /// Room the column wants before it is dropped as the List narrows.
  public var minimumWidth: CGFloat {
    switch self {
    case .name: 120
    case .kind: 80
    case .about: 110
    case .changed: 88
    case .rating: 64
    case .flag: 72
    case .label: 80
    case .camera: 120
    case .lens: 140
    case .iso: 56
    case .aperture: 72
    case .shutter: 72
    case .size: 72
    case .taken: 96
    }
  }

  /// Share of the flexible width in `BrowseListColumns`. Name and About
  /// keep the design's 2 : 1.5 lead; the rest take an even share.
  public var layoutWeight: CGFloat {
    switch self {
    case .name: 2
    case .about: 1.5
    case .camera, .lens: 1.5
    case .taken: 1.25
    case .changed: 1.1
    case .size: 0.9
    case .iso, .aperture, .shutter, .flag: 0.8
    case .rating: 0.7
    case .kind, .label: 1
    }
  }

  /// The columns that fit in `width`, hiding later columns first and
  /// keeping Name and About until nothing else remains. The thumbnail
  /// lead and the gaps between columns count against the width. A
  /// missing width keeps every column.
  public func visibleColumns(
    in columns: [BrowseColumn], width: CGFloat?, thumbnailWidth: CGFloat = 56, gap: CGFloat = 16
  ) -> [BrowseColumn] {
    guard let width else { return columns }
    var kept = columns
    func neededWidth(of columns: [BrowseColumn]) -> CGFloat {
      thumbnailWidth + columns.reduce(0) { $0 + $1.minimumWidth }
        + gap * CGFloat(columns.count)
    }
    while kept.count > 1, neededWidth(of: kept) > width,
      let lastDroppable = kept.lastIndex(where: { !$0.isPinned }) {
      kept.remove(at: lastDroppable)
    }
    return kept
  }

  /// With `column` added (at the end, so it drops first when the List
  /// narrows) or removed, whichever the current set needs. Name and
  /// About are pinned and never toggle off.
  public func toggled(_ column: BrowseColumn, in columns: [BrowseColumn]) -> [BrowseColumn] {
    guard !column.isPinned else { return columns }
    if columns.contains(column) { return columns.filter { $0 != column } }
    return columns + [column]
  }

  /// A stored column set made safe to show: duplicates dropped in order,
  /// Name moved first, and About appended when a stored set lost it.
  /// An empty set reads as the defaults.
  public static func normalized(_ columns: [BrowseColumn]) -> [BrowseColumn] {
    guard !columns.isEmpty else { return defaults }
    var result: [BrowseColumn] = []
    for column in columns where !result.contains(column) { result.append(column) }
    if let nameIndex = result.firstIndex(of: .name) {
      result.remove(at: nameIndex)
    }
    result.insert(.name, at: 0)
    if !result.contains(.about) { result.append(.about) }
    return result
  }

  /// A file size the way the Size column shows it, such as "1.2 MB".
  public static func formattedSize(_ bytes: Int64) -> String {
    ByteCountFormatter.string(fromByteCount: bytes, countStyle: .file)
  }
}
