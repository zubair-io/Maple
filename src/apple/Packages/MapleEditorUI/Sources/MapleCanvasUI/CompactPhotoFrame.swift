// CompactPhotoFrame.swift — where a compact iPhone screen draws the photo.
//
// Preview fits its photo in this frame, and the phone editor fits the photo
// in the same one, so Edit and Back swap only the chrome around a photo that
// stays put (#6613). The editor's controls float over the bottom of a tall
// photo, which the user can pan clear of them.

import CoreGraphics
import MapleUI

public enum CompactPhotoFrame {
  /// Widths below this use the compact layout and this frame. Wider screens
  /// draw the photo edge to edge.
  public static let maximumWidth: CGFloat = 600

  /// The margin either side of the photo.
  public static let sideInset: CGFloat = 8

  /// The band kept clear under the photo. Preview's bar is taller and lies
  /// over the photo's foot, as the phone editor's controls do.
  public static let bottomBand = MuiFilmstripRowMetrics.height

  public static func applies(toWidth width: CGFloat) -> Bool {
    width < maximumWidth
  }

  /// The frame as chrome covering `viewport` (global space): the side
  /// margins and the band along the bottom.
  public static func coverFrames(in viewport: CGRect) -> [CGRect] {
    return [
      CGRect(x: viewport.minX, y: viewport.minY, width: sideInset, height: viewport.height),
      CGRect(
        x: viewport.maxX - sideInset, y: viewport.minY, width: sideInset, height: viewport.height),
      CGRect(
        x: viewport.minX, y: viewport.maxY - bottomBand, width: viewport.width, height: bottomBand),
    ]
  }
}
