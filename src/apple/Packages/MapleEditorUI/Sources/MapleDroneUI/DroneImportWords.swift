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
    guard !contents.items.isEmpty else { return isReading ? "\(place) · reading" : place }
    let parts: [String?] = [
      place, DJICount(contents.items).text,
      session.isScanning
        ? (listReading ?? panoramaSearch).lowercased()
        : DJIDay.range(of: DJIDay.days(of: contents.items)),
    ]
    return parts.compactMap { $0 }.joined(separator: " · ")
  }

  /// What the drone's list is asked for, or nil once it is done.
  var listReading: String? {
    let contents = session.contents
    if contents.listReport == nil { return "Reading the list of photos and videos" }
    return contents.isReadingEveryFile
      ? "Reading interval and burst photos" : nil
  }

  /// The drone names its panoramas in its list, or Maple looks for them.
  var panoramaSearch: String {
    session.contents.scan.listed == nil ? "Looking for panoramas" : "Reading panoramas"
  }

  /// The way to the photos has the screen until there is one to show.
  var isReading: Bool { session.isScanning && session.contents.items.isEmpty }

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
    case .unreachable: "Maple could not reach the drone"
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

  nonisolated static func size(_ bytes: Int64) -> String {
    bytes.formatted(.byteCount(style: .file))
  }

  // MARK: Copying

  var copiedLine: String {
    "\(DJICount.plural(session.copying.copiedFiles, "file")) copied"
  }

  /// "Panorama 001_0437 · file 8 of 22"
  var currentLine: String {
    guard let item = currentItem else { return "Getting ready" }
    let copying = session.copying
    let name = item.kindName == "Photo" ? item.name : "\(item.kindName) \(item.name)"
    return copying.originals > 1
      ? "\(name) · file \(copying.original) of \(copying.originals)" : name
  }

  var stoppedDetail: String {
    let reason: String? =
      switch session.phase {
      case .stopped(.failed(let message)): message
      case .stopped(.unreachable):
        session.joinsForYou
          ? "Switch the drone on, keep it close and close DJI Fly, then try again."
          : "Switch the drone on, join its Wi-Fi in Settings, then try again."
      case .stopped where session.joinsForYou:
        "Carry on connects to the drone again and goes on from here."
      case .stopped: "Join the drone’s Wi-Fi in Settings, then carry on."
      default: nil
      }
    let safe =
      session.copying.copiedFiles > 0
      ? "The finished ones are safe in \(destination.name)." : nil
    let unfinished = currentItem.flatMap { item in
      item.isVideo
        ? heldLine(of: item)
        : session.copying.originals > 1 && session.copying.copiedFiles > 0
          ? "\(item.kindName) \(item.name) is not complete yet, so it is marked unfinished." : nil
    }
    return [reason, safe, unfinished].compactMap { $0 }.joined(separator: " ")
  }

  /// What an import that ended early left on the drone.
  var leftLine: String? {
    let left = session.leftToCopy
    guard left > 0 else { return nil }
    let some = "\(left) of the \(session.itemsToCopy.count) you chose"
    let line =
      session.copying.skipped.count == left
      ? "\(some) could not be copied."
      : "\(some) \(left == 1 ? "is" : "are") not all here yet."
    return session.joinsForYou
      ? "\(line) Carry on tries again." : "\(line) Carry on needs the drone’s Wi-Fi."
  }

  private func heldLine(of video: DJIImportItem) -> String? {
    let held = session.bytesHeld(of: video)
    return held > 0 ? "\(Self.size(held)) of the last video is kept for when you carry on." : nil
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
      return Bar(count: nil, size: "", isShort: false, canImport: false)
    }
    let (bytes, unmeasured) = session.chosenSize(besides: originalsHere)
    let shortage = room.flatMap { session.shortage(in: $0, besides: originalsHere) }
    let isShort = shortage != nil
    let unread = session.storageWithUnreadPhotos.map(unreadPhotos)
    let needed = [
      bytes > 0 || unmeasured == 0 ? Self.size(shortage ?? bytes) : nil,
      unmeasured > 0 ? DJICount.plural(unmeasured, "panorama") : nil,
    ].compactMap { $0 }.joined(separator: ", plus ")
    let free = room?.folder.map { "\(Self.size($0)) free" }
    return Bar(
      count: DJICount(chosen).text,
      size: isShort
        ? "Not enough room: needs \(needed), \(free ?? "")"
        : unread ?? [needed, free].compactMap { $0 }.joined(separator: " · "),
      isShort: isShort, canImport: !isShort && unread == nil)
  }

  private func unreadPhotos(on storage: DJIDroneSession.Storage) -> String {
    if storage != session.storage {
      return "Open \(Self.name(of: storage)) to read the rest of its photos"
    }
    return session.isScanning
      ? "Reading the rest of the photos" : "Reading stopped before all photos were listed"
  }
}
