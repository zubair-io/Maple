import CoreGraphics

/// The Transit 5.4 justified grid: each line of photos keeps every photo's
/// own shape and fills the width, at a height near the tile size.
public enum JustifiedLines {
  public struct Line: Equatable, Sendable {
    public let range: Range<Int>
    public let height: CGFloat
  }

  /// Splits photos into lines that fill `width`. A line ends where its height
  /// comes nearest to `target`; the photos left at the end keep `target`
  /// rather than stretch.
  public static func split(
    _ aspects: [CGFloat], width: CGFloat, target: CGFloat, gap: CGFloat
  ) -> [Line] {
    func height(_ sum: CGFloat, _ count: Int) -> CGFloat {
      (width - gap * CGFloat(count - 1)) / sum
    }
    var lines: [Line] = []
    var start = 0
    while start < aspects.count {
      var end = start + 1
      var sum = aspects[start]
      while end < aspects.count, height(sum, end - start) > target {
        sum += aspects[end]
        end += 1
      }
      let count = end - start
      let full = height(sum, count)
      guard full <= target else {
        lines.append(Line(range: start..<end, height: target))
        break
      }
      let shorter = count > 1 ? height(sum - aspects[end - 1], count - 1) : .infinity
      let endsBefore = shorter - target < target - full
      let line =
        endsBefore
        ? Line(range: start..<(end - 1), height: shorter) : Line(range: start..<end, height: full)
      lines.append(line)
      start = line.range.upperBound
    }
    return lines
  }
}
