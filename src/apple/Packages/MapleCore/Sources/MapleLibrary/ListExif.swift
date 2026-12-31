import Foundation
import MapleFormats

/// EXIF facts for one List row (#6743), already formatted as the column
/// shows them. Every field stays `nil` when the file carries no such
/// entry, so a row renders an empty cell rather than a guessed value.
///
/// This is plain data: it reads no file. `read(from:)` is the only entry
/// point and callers must invoke it off the main actor / off the row
/// draw path, then cache the result — never in row rendering.
public struct ListExif: Sendable, Equatable {
  /// Camera Model, e.g. "ILCE-7C".
  public var camera: String?
  /// Lens, e.g. "FE 35mm F1.4 GM".
  public var lens: String?
  /// Exposure ISO, e.g. 400.
  public var iso: Int?
  /// Aperture as an f-number, e.g. 2.8.
  public var aperture: Double?
  /// Shutter, e.g. "1/250 s".
  public var shutter: String?

  public init(
    camera: String? = nil,
    lens: String? = nil,
    iso: Int? = nil,
    aperture: Double? = nil,
    shutter: String? = nil
  ) {
    self.camera = camera
    self.lens = lens
    self.iso = iso
    self.aperture = aperture
    self.shutter = shutter
  }

  /// `true` when every fact is missing, i.e. the file had no usable
  /// EXIF for the List columns. Callers may skip re-reading a cached
  /// empty result only if they have a reason to — an empty result is
  /// still a result, and re-reading it on every cache miss would
  /// repeat the same ImageIO work.
  public var isEmpty: Bool {
    camera == nil && lens == nil && iso == nil && aperture == nil && shutter == nil
  }

  /// Read the five List EXIF facts from a file URL, using the values
  /// `ImageMetadataReader.readExifProperties(from:)` already formats
  /// (Camera / Model, Camera / Lens, Exposure / ISO, Exposure /
  /// Aperture, Exposure / Shutter). No file is opened when the URL has
  /// no readable metadata — the returned value is simply empty.
  ///
  /// Synchronous and `nonisolated`: call it from a background task /
  /// actor, never from a row body or another main-actor context.
  public nonisolated static func read(from url: URL) -> ListExif {
    var result = ListExif()
    for entry in ImageMetadataReader.readExifProperties(from: url) {
      switch (entry.section, entry.label) {
      case ("Camera", "Model"):
        if result.camera == nil { result.camera = entry.value }
      case ("Camera", "Lens"):
        if result.lens == nil { result.lens = entry.value }
      case ("Exposure", "ISO"):
        if result.iso == nil { result.iso = Int(entry.value) }
      case ("Exposure", "Aperture"):
        if result.aperture == nil {
          result.aperture = Double(
            entry.value.drop(while: { $0 != "/" }).dropFirst().trimmingCharacters(in: .whitespaces))
        }
      case ("Exposure", "Shutter"):
        if result.shutter == nil { result.shutter = entry.value }
      default:
        continue
      }
    }
    return result
  }
}
