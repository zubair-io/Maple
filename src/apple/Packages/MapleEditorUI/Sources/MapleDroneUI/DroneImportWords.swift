import Foundation
import MapleDJI
import MapleUI

#if os(iOS)
  import UIKit
#endif

/// What the panel says about where the import stands.
extension DroneImportModel {
  /// The quiet line under the drone's name.
  var meta: String {
    switch session.phase {
    case .finding: "Bluetooth · looking nearby"
    case .pairing, .approving: "Bluetooth · asking the drone"
    case .notApproved: "The drone did not accept this \(Self.deviceName)"
    case .joining: "Wi-Fi · joining the drone"
    case .joinYourself: "Could not pair over Bluetooth"
    case .browsing: browsingMeta
    case .lost: "The connection ended"
    case .copying: "Copying to \(destination.name)"
    case .stopped(let stop): Self.words(for: stop)
    case .done:
      session.copying.finished.count < session.copying.items.count
        ? "Import ended early" : "Import finished"
    }
  }

  private var browsingMeta: String {
    let contents = session.contents
    let place = Self.name(of: session.storage)
    guard !contents.items.isEmpty else {
      return session.isScanning ? "\(place) · reading" : place
    }
    if isReading { return "\(place) · reading" }
    let parts: [String?] = [
      place, DJICount(contents.items).text,
      session.isScanning
        ? "still looking for panoramas" : DJIDay.range(of: DJIDay.days(of: contents.items)),
    ]
    return parts.compactMap { $0 }.joined(separator: " · ")
  }

  /// The search for panoramas has the screen, until it ends or is skipped.
  var isReading: Bool { session.isScanning && !skipsReading }

  static func name(of storage: DJIDroneSession.Storage) -> String {
    switch storage {
    case .internal: "Internal"
    case .microSD: "microSD"
    case .ssd: "SSD"
    }
  }

  private static func words(for stop: DJIDroneSession.Stop) -> String {
    switch stop {
    case .byReader: "You stopped the import"
    case .wifiDropped: "The drone’s Wi-Fi dropped"
    case .leftMaple: "Maple was in the background too long"
    case .failed: "The import could not go on"
    }
  }

  static var deviceName: String {
    #if os(iOS)
      UIDevice.current.model
    #else
      "Mac"
    #endif
  }

  static func size(_ bytes: Int64) -> String { bytes.formatted(.byteCount(style: .file)) }

  /// What "Copy details" puts on the clipboard.
  static func report(of problem: DJIListProblem) -> String {
    let build = Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "?"
    return "Maple build \(build), drone photo list\n\(problem.details)"
  }

  // MARK: Copying

  var copiedLine: String {
    "\(DJICount.plural(session.copying.copiedFiles, "file")) copied"
  }

  /// "Panorama 001_0437 · file 8 of 22"
  var currentLine: String {
    guard let item = currentItem else { return "Getting ready" }
    let copying = session.copying
    return item.isPanorama && copying.originals > 0
      ? "Panorama \(item.name) · file \(copying.original) of \(copying.originals)"
      : item.isPanorama ? "Panorama \(item.name)" : item.name
  }

  var stoppedDetail: String {
    let reason: String? =
      if case .stopped(.failed(let message)) = session.phase { message } else { nil }
    let safe =
      session.copying.copiedFiles > 0
      ? "The finished ones are safe in \(destination.name)." : nil
    let unfinished = currentItem.flatMap { item in
      item.isPanorama && session.copying.copiedFiles > 0
        ? "Panorama \(item.name) is not complete yet, so it is marked unfinished." : nil
    }
    return [reason, safe, unfinished].compactMap { $0 }.joined(separator: " ")
  }

  private var currentItem: DJIImportItem? {
    session.copying.current.flatMap { id in session.itemsToCopy.first { $0.id == id } }
  }

  var stitchTitle: String? {
    let count = session.result.panoramas.count
    guard count > 0, hooks.onStitch != nil else { return nil }
    return count == 1 ? "Stitch the panorama" : "Stitch \(count) panoramas"
  }

  // MARK: The bar

  struct Bar: Equatable {
    let count: String?
    let size: String
    /// There is no room for what is chosen.
    let isShort: Bool
    let canImport: Bool
  }

  var bar: Bar? {
    guard session.phase == .browsing, !session.contents.items.isEmpty else { return nil }
    let chosen = session.chosen
    guard !chosen.isEmpty else {
      return isReading ? nil : Bar(count: nil, size: "", isShort: false, canImport: false)
    }
    let (bytes, unmeasured) = session.chosenSize(besides: originalsHere)
    let isShort = freeBytes.map { $0 < bytes } ?? false
    let needed = [
      bytes > 0 || unmeasured == 0 ? Self.size(bytes) : nil,
      unmeasured > 0 ? DJICount.plural(unmeasured, "panorama") : nil,
    ].compactMap { $0 }.joined(separator: ", plus ")
    let free = freeBytes.map { "\(Self.size($0)) free" }
    return Bar(
      count: DJICount(chosen).text,
      size: isShort
        ? "Not enough room: needs \(needed), \(free ?? "")"
        : [needed, free].compactMap { $0 }.joined(separator: " · "),
      isShort: isShort, canImport: !isShort)
  }
}
