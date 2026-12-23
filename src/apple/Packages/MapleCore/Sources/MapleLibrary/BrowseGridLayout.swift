import CoreGraphics

/// The sizes the grid is laid out with; the view reads them from the design
/// tokens and its own width.
public struct BrowseGridMetrics: Equatable, Sendable {
  /// How a section names itself: in a column left of its photos, or in a bar
  /// above them.
  public enum Heading: Equatable, Sendable {
    /// `width` is the column's, `above` the space over each day and `label`
    /// the height its two lines need.
    case gutter(width: CGFloat, above: CGFloat, label: CGFloat)
    case bar(height: CGFloat)
  }

  public let width: CGFloat
  public let target: CGFloat
  public let gap: CGFloat
  public let heading: Heading

  public init(width: CGFloat, target: CGFloat, gap: CGFloat, heading: Heading) {
    self.width = width
    self.target = target
    self.gap = gap
    self.heading = heading
  }
}

/// Where every section heading and photo of the grid sits, folded sections'
/// photos left out.
public struct BrowseGridLayout: Sendable {
  public struct Heading: Identifiable, Sendable {
    public let id: String
    public let section: Int
    public let frame: CGRect
  }

  public struct Photo: Identifiable, Sendable {
    public let asset: AssetRef
    public let aspect: CGFloat
    public let frame: CGRect
    public var id: AssetRef.ID { asset.id }
  }

  public let headings: [Heading]
  public let photos: [Photo]
  public let height: CGFloat
  private let lines: [Range<Int>]

  public init(
    sections: [BrowseSection], folded: Set<String>, metrics: BrowseGridMetrics,
    aspectOf: (AssetRef) -> CGFloat
  ) {
    var headings: [Heading] = []
    var photos: [Photo] = []
    var lines: [Range<Int>] = []
    var top: CGFloat = 0
    for (index, section) in sections.enumerated() {
      let isNamed = !section.title.isEmpty
      let start = top
      let (left, lead, least): (CGFloat, CGFloat, CGFloat) =
        switch metrics.heading {
        case _ where !isNamed: (0, 0, 0)
        case .gutter(let width, let above, let label): (width, above, above + label)
        case .bar(let height): (0, height, height)
        }
      top += lead
      if !folded.contains(section.id) {
        let aspects = section.assets.map(aspectOf)
        let split = JustifiedLines.split(
          aspects, width: max(metrics.width - left, 1), target: metrics.target, gap: metrics.gap)
        for line in split {
          let first = photos.count
          var x = left
          for position in line.range {
            let width = aspects[position] * line.height
            photos.append(
              Photo(
                asset: section.assets[position], aspect: aspects[position],
                frame: CGRect(x: x, y: top, width: width, height: line.height)))
            x += width + metrics.gap
          }
          lines.append(first..<photos.count)
          top += line.height + metrics.gap
        }
      }
      top = max(top, start + least)
      guard isNamed else { continue }
      headings.append(
        Heading(
          id: section.id, section: index,
          frame: Self.headingFrame(metrics, top: start)))
    }
    self.headings = headings
    self.photos = photos
    self.lines = lines
    self.height = top
  }

  private static func headingFrame(_ metrics: BrowseGridMetrics, top: CGFloat) -> CGRect {
    switch metrics.heading {
    case .gutter(let width, let above, let label):
      CGRect(x: 0, y: top + above, width: width, height: label)
    case .bar(let height):
      CGRect(x: 0, y: top, width: metrics.width, height: height)
    }
  }

  /// The photos and headings that touch `span` down the grid, and `kept`,
  /// which stays drawn so it can be scrolled to from anywhere.
  public func shown(
    in span: ClosedRange<CGFloat>, keeping kept: AssetRef.ID?
  ) -> (headings: [Heading], photos: [Photo]) {
    let first = Self.firstIndex(in: lines.count) {
      photos[lines[$0].lowerBound].frame.maxY >= span.lowerBound
    }
    let last = Self.firstIndex(in: lines.count) {
      photos[lines[$0].lowerBound].frame.minY > span.upperBound
    }
    let near = first < last ? photos[lines[first].lowerBound..<lines[last - 1].upperBound] : []
    let away = kept.flatMap { id in
      near.contains { $0.id == id } ? nil : photos.first { $0.id == id }
    }
    return (
      headings.filter { $0.frame.maxY >= span.lowerBound && $0.frame.minY <= span.upperBound },
      Array(near) + [away].compactMap { $0 }
    )
  }

  /// The photo on the line above or below `id` whose middle is nearest.
  public func neighbour(of id: AssetRef.ID, forward: Bool) -> AssetRef.ID? {
    guard let position = photos.firstIndex(where: { $0.id == id }) else { return nil }
    let line = Self.firstIndex(in: lines.count) { lines[$0].upperBound > position }
    let next = line + (forward ? 1 : -1)
    guard lines.indices.contains(next) else { return nil }
    let middle = photos[position].frame.midX
    return photos[lines[next]].min { abs($0.frame.midX - middle) < abs($1.frame.midX - middle) }?.id
  }

  private static func firstIndex(in count: Int, where matches: (Int) -> Bool) -> Int {
    var (low, high) = (0, count)
    while low < high {
      let middle = (low + high) / 2
      if matches(middle) { high = middle } else { low = middle + 1 }
    }
    return low
  }
}
