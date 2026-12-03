// InfoPanelView+VM.swift — pure derivations for S6 InfoPanelView.
//
// Co-located sibling of InfoPanelView.swift. Per the project convention
// (issue #192), every SwiftUI view with non-trivial derivation gets a
// `+VM.swift` sibling whose contents are unit-testable in isolation. To
// preserve that guarantee this file MUST NOT `import SwiftUI` — a grep
// gate in CI enforces it.
//
// What lives here:
//   • `cameraLocationRows` — projects an `ImageMetadataReader.ExifEntry`
//     array (the existing EXIF source-of-truth) into the spec's
//     Body/Lens/Aperture/Shutter/ISO/Focal/Coords grid, with "—"
//     fallback per row. Body folds Make + Model into one row.

import Foundation
import MapleLibrary

// MARK: - InfoPanelVM

enum InfoPanelVM {

  /// One row in the Camera & Location grid.
  struct Row: Identifiable, Equatable {
    let id: String  // stable label slug
    let label: String
    let value: String
  }

  /// Project EXIF entries into the Camera & Location grid. Missing rows
  /// render as "—" so the layout reserves consistent vertical space
  /// regardless of the image (a phone snapshot and a 100MP RAW with
  /// full GPS produce the same row count).
  ///
  /// `folder` is the asset's containing folder and drives the clickable
  /// "Folder" row (#2518). A photo with no folder to show (PhotoKit, a
  /// photo an app lists from its own server) has no Folder row: an app that
  /// shows the photo's place in its own part of the pane would otherwise
  /// show two, the first one empty (#6394).
  static func cameraLocationRows(
    from entries: [ImageMetadataReader.ExifEntry],
    folder: String? = nil
  ) -> [Row] {
    let make = value(entries, section: "Camera", label: "Make")
    let model = value(entries, section: "Camera", label: "Model")
    let lens = value(entries, section: "Camera", label: "Lens")
    let date = value(entries, section: "Camera", label: "Date Taken")
    let aper = value(entries, section: "Exposure", label: "Aperture")
    let shut = value(entries, section: "Exposure", label: "Shutter")
    let iso = value(entries, section: "Exposure", label: "ISO")
    let focal = value(entries, section: "Exposure", label: "Focal Length")
    let dimensions = value(entries, section: "Image", label: "Resolution")
    let lat = value(entries, section: "GPS", label: "Latitude")
    let lon = value(entries, section: "GPS", label: "Longitude")

    // Body folds Make + Model into one row — that's how users read
    // camera identity (the spec table says "Body (camera + model)").
    let body = combineMakeModel(make: make, model: model)

    let coords = combineCoords(lat: lat, lon: lon)

    // Folder has no EXIF fallback — a PhotoKit asset has no folder to open.
    let sizeValue = value(entries, section: "File", label: "Size")

    let rows = [
      Row(id: "body", label: "Body", value: body),
      Row(id: "taken", label: "Taken", value: date ?? "—"),
      Row(id: "lens", label: "Lens", value: lens ?? "—"),
      Row(id: "aperture", label: "Aperture", value: aper ?? "—"),
      Row(id: "shutter", label: "Shutter", value: shut ?? "—"),
      Row(id: "iso", label: "ISO", value: iso ?? "—"),
      Row(id: "focal", label: "Focal", value: focal ?? "—"),
      Row(id: "dimensions", label: "Dimensions", value: dimensions ?? "—"),
      Row(id: "coords", label: "Coords", value: coords),
      Row(id: "size", label: "Size", value: sizeValue ?? "—"),
    ]
    guard let folder else { return rows }
    return rows + [Row(id: "folder", label: "Folder", value: folder)]
  }

  static func combineMakeModel(make: String?, model: String?) -> String {
    switch (make, model) {
    case (let m?, let n?):
      // Strip leading make prefix from the model when manufacturers
      // pre-pend it ("Canon EOS R5" with Make="Canon" → "Canon EOS R5",
      // not "Canon Canon EOS R5").
      let trimmedModel = n.hasPrefix(m + " ") ? n : (m + " " + n)
      return trimmedModel.trimmingCharacters(in: .whitespaces)
    case (let m?, nil):
      return m
    case (nil, let n?):
      return n
    default:
      return "—"
    }
  }

  static func combineCoords(lat: String?, lon: String?) -> String {
    switch (lat, lon) {
    case (let a?, let o?): return "\(a), \(o)"
    case (let a?, nil): return a
    case (nil, let o?): return o
    default: return "—"
    }
  }

  /// First matching entry's value, or `nil`.
  static func value(
    _ entries: [ImageMetadataReader.ExifEntry],
    section: String,
    label: String
  ) -> String? {
    entries.first(where: { $0.section == section && $0.label == label })?.value
  }
}
