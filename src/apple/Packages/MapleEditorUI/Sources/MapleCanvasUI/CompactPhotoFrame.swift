// CompactPhotoFrame.swift — where a compact iPhone screen draws the photo.
//
// Preview fits its photo in this frame, and the phone editor fits the photo
// in the same one, so Edit and Back swap only the chrome around a photo that
// stays put (#6613). The editor's controls float over the bottom of a tall
// photo, which the user can pan clear of them.

import CoreGraphics

public enum CompactPhotoFrame {
  /// Widths below this use the compact layout: the horizontal filmstrip and
  /// this frame. Wider screens use Preview's rail.
  public static let maximumWidth: CGFloat = 600

  /// The margin either side of the photo.
  public static let sideInset: CGFloat = 8

  public static func applies(toWidth width: CGFloat) -> Bool {
    width < maximumWidth
  }

  /// The frame as chrome covering `viewport` (global space): the side
  /// margins and the filmstrip's band along the bottom.
  public static func coverFrames(in viewport: CGRect) -> [CGRect] {
    let bottomBand = AssetFilmstrip.height
    return [
      CGRect(x: viewport.minX, y: viewport.minY, width: sideInset, height: viewport.height),
      CGRect(
        x: viewport.maxX - sideInset, y: viewport.minY, width: sideInset, height: viewport.height),
      CGRect(
        x: viewport.minX, y: viewport.maxY - bottomBand, width: viewport.width, height: bottomBand),
    ]
  }
}
