import Foundation
import MapleFormats

/// The camera line under the title in Preview's bottom bar (Transit 5.4):
/// "X-T5 · 23 mm · f/8 · 1/500 · ISO 160 · Saturday 7 March". Missing facts
/// drop out rather than leaving gaps.
public enum PreviewExifLine {
  public static func text(
    from entries: [ImageMetadataReader.ExifEntry], locale: Locale = .current
  ) -> String {
    let value = { (section: String, label: String) in
      entries.first { $0.section == section && $0.label == label }?.value
    }
    let parts: [String?] = [
      value("Camera", "Model"),
      value("Exposure", "Focal Length"),
      value("Exposure", "Aperture").map(trimmingWholeStop),
      value("Exposure", "Shutter").map(trimmingSeconds),
      value("Exposure", "ISO").map { "ISO \($0)" },
      value("Camera", "Date Taken").flatMap { day(of: $0, locale: locale) },
    ]
    return parts.compactMap { $0?.isEmpty == false ? $0 : nil }.joined(separator: " · ")
  }

  static func trimmingWholeStop(_ aperture: String) -> String {
    aperture.hasSuffix(".0") ? String(aperture.dropLast(2)) : aperture
  }

  static func trimmingSeconds(_ shutter: String) -> String {
    shutter.hasPrefix("1/") && shutter.hasSuffix(" s") ? String(shutter.dropLast(2)) : shutter
  }

  static func day(of taken: String, locale: Locale) -> String? {
    let parser = DateFormatter()
    parser.locale = Locale(identifier: "en_US_POSIX")
    parser.dateFormat = "yyyy-MM-dd HH:mm:ss"
    guard let date = parser.date(from: taken) else { return nil }
    let out = DateFormatter()
    out.locale = locale
    out.setLocalizedDateFormatFromTemplate("EEEEdMMMM")
    return out.string(from: date)
  }
}
