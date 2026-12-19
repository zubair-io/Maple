import Foundation
import MapleFormats
import Testing

@testable import MapleLibrary

@Suite("Preview camera line")
struct PreviewExifLineTests {
  typealias Entry = ImageMetadataReader.ExifEntry

  @Test("Reads like the design's line")
  func full() {
    let entries = [
      Entry(section: "Camera", label: "Make", value: "FUJIFILM"),
      Entry(section: "Camera", label: "Model", value: "X-T5"),
      Entry(section: "Camera", label: "Date Taken", value: "2026-03-07 11:40:00"),
      Entry(section: "Exposure", label: "Focal Length", value: "23 mm"),
      Entry(section: "Exposure", label: "Aperture", value: "f/8.0"),
      Entry(section: "Exposure", label: "Shutter", value: "1/500 s"),
      Entry(section: "Exposure", label: "ISO", value: "160"),
    ]
    #expect(
      PreviewExifLine.text(from: entries, locale: Locale(identifier: "en_GB"))
        == "X-T5 · 23 mm · f/8 · 1/500 · ISO 160 · Saturday 7 March")
  }

  @Test("Missing facts drop out and long exposures keep their unit")
  func partial() {
    let entries = [
      Entry(section: "Exposure", label: "Aperture", value: "f/5.6"),
      Entry(section: "Exposure", label: "Shutter", value: "2 s"),
    ]
    #expect(PreviewExifLine.text(from: entries) == "f/5.6 · 2 s")
    #expect(PreviewExifLine.text(from: []) == "")
  }
}
