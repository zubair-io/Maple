import CoreGraphics
import Foundation
import ImageIO
import MapleDJI
import Observation

/// One import from a drone into one folder, as the panel shows it.
@MainActor
@Observable
public final class DroneImportModel {
  public let session: DJIDroneSession
  public internal(set) var destination: DroneImportDestination
  let hooks: DroneImportHooks
  /// Videos are apart from photos, as one can be larger than all of those.
  enum Shelf: String, CaseIterable {
    case photos = "Photos"
    case videos = "Videos"
  }

  private var pickedShelf: Shelf?
  private(set) var room: DJIRoom?
  private(set) var originalsHere = DJIOriginalsHere()
  @ObservationIgnored private var laidOut: (key: DroneGridLayout.Key, rows: [DroneGridRow])?
  @ObservationIgnored private let pictures = NSCache<NSString, CGImage>()

  public init(
    session: DJIDroneSession, destination: DroneImportDestination, hooks: DroneImportHooks
  ) {
    self.session = session
    self.destination = destination
    self.hooks = hooks
    measureRoom()
  }

  public var title: String { session.name ?? "Import" }

  public func moveDestination(to destination: DroneImportDestination) {
    guard !session.isImporting else { return }
    self.destination = destination
    measureRoom()
  }

  /// The panel is going away. A copy goes on without it, and an unfinished one
  /// waits to be carried on; anything else ends here. Returns whether the
  /// model is still needed.
  public func leave() -> Bool {
    if session.isImporting { return true }
    if case .stopped = session.phase { return true }
    if session.phase == .done, session.leftToCopy > 0 { return true }
    session.close()
    return false
  }

  func start() {
    guard session.phase == .finding, !session.isImporting else { return }
    session.find()
  }

  func tryAgain() { session.tryAgain() }
  func open(_ storage: DJIDroneSession.Storage) {
    guard storage != session.storage else { return }
    pickedShelf = nil
    session.open(storage)
  }
  func importMore() { session.reconnect() }

  func importChosen() { copy { session.importChosen(into: $0) } }
  func carryOn() { copy { session.carryOn(into: $0) } }

  private func copy(_ begin: (URL) -> Task<Void, Never>?) {
    let destination = destination
    let endAccess = destination.beginAccess()
    guard let copying = begin(destination.folder) else { return endAccess() }
    Task {
      await copying.value
      endAccess()
      measureRoom()
      hooks.onImported(session.result, destination)
    }
  }

  func measureRoom() {
    destination.withAccess {
      room = session.room(at: destination.folder)
      originalsHere = session.originalsHere(in: destination.folder)
    }
  }

  /// Two drones name their folders alike.
  private func pictureKey(_ item: DJIImportItem) -> NSString {
    "\(session.drone?.id.uuidString ?? ""):\(item.id)" as NSString
  }

  // MARK: The grid

  /// The switch between photos and videos is there only with both to show.
  var hasBothShelves: Bool {
    let items = session.contents.items
    return items.contains(where: \.isVideo) && !items.allSatisfy(\.isVideo)
  }

  var shelf: Shelf {
    let items = session.contents.items
    if let pickedShelf, items.contains(where: { $0.isVideo == (pickedShelf == .videos) }) {
      return pickedShelf
    }
    return items.contains { !$0.isVideo } || items.isEmpty ? .photos : .videos
  }

  /// Panoramas that turn up later leave the shelf that is on screen there.
  func settleShelf() {
    guard pickedShelf == nil, !session.contents.items.isEmpty else { return }
    pickedShelf = shelf
  }

  func open(_ shelf: Shelf) { pickedShelf = shelf }

  #if DEBUG
    /// For the design audit, which cannot tap.
    public func openVideos() { open(.videos) }
  #endif

  /// What the grid shows: the photos or the videos on this storage while
  /// choosing, and only what is being copied from then on.
  var shown: [DJIImportItem] {
    switch session.phase {
    case .copying, .stopped, .done: session.itemsToCopy
    default: session.contents.items.filter { $0.isVideo == (shelf == .videos) }
    }
  }

  func rows(width: CGFloat, isPhone: Bool) -> [DroneGridRow] {
    let key = DroneGridLayout.Key(items: shown, width: width, isPhone: isPhone)
    if let laidOut, laidOut.key == key { return laidOut.rows }
    let rows = DroneGridLayout.rows(for: key)
    laidOut = (key, rows)
    return rows
  }

  func tile(for item: DJIImportItem) -> DroneTileState {
    let copying = session.copying
    switch session.phase {
    case .copying, .stopped, .done:
      if copying.finished.contains(item.id) { return .finished }
      if copying.current == item.id, session.phase != .done {
        return .current(
          fraction: copying.currentFraction, original: copying.original, of: copying.originals)
      }
      return session.phase == .done ? .leftOut : .waiting
    default:
      let standing = session.standing(of: item)
      return standing == .imported
        ? .imported
        : .open(
          isChosen: session.selection.contains(item.id), isUnfinished: standing == .unfinished)
    }
  }

  func choice(in day: DJIDay) -> DroneDayChoice {
    guard session.phase == .browsing else { return .none }
    let new = day.items.filter { session.standing(of: $0) != .imported }
    if new.isEmpty { return .allImported }
    return new.allSatisfy { session.selection.contains($0.id) } ? .clear : .select
  }

  func choose(_ day: DJIDay, isChosen: Bool) { session.setChosen(day.items, to: isChosen) }

  func chooseAllNew() { session.setChosen(shown, to: true) }

  var hasNewToChoose: Bool {
    shown.contains {
      session.standing(of: $0) != .imported && !session.selection.contains($0.id)
    }
  }

  /// The camera's own preview, at the size a tile needs.
  func picture(of item: DJIImportItem) async -> CGImage? {
    if let known = pictures.object(forKey: pictureKey(item)) { return known }
    guard let data = await session.thumbnail(for: item) else {
      return nil
    }
    let decoding = Task.detached(priority: .userInitiated) { Self.decode(data) }
    guard let picture = await decoding.value else { return nil }
    pictures.setObject(picture, forKey: pictureKey(item))
    return picture
  }

  nonisolated private static func decode(_ data: Data) -> CGImage? {
    guard let source = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
    return CGImageSourceCreateThumbnailAtIndex(
      source, 0,
      [
        kCGImageSourceCreateThumbnailFromImageAlways: true,
        kCGImageSourceCreateThumbnailWithTransform: true,
        kCGImageSourceShouldCacheImmediately: true,
        kCGImageSourceThumbnailMaxPixelSize: 720,
      ] as CFDictionary)
  }
}

extension DroneImportModel: Hashable {
  public nonisolated static func == (lhs: DroneImportModel, rhs: DroneImportModel) -> Bool {
    lhs === rhs
  }

  public nonisolated func hash(into hasher: inout Hasher) {
    hasher.combine(ObjectIdentifier(self))
  }
}
