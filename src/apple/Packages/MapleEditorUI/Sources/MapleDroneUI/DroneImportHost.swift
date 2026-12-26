import Foundation
import MapleDJI

/// The folder an import copies into, and what gives access to it.
public struct DroneImportDestination: Equatable, Sendable {
  public let name: String
  public let folder: URL
  /// The URL whose security scope covers `folder`; the folder itself when it
  /// needs none.
  public let scope: URL

  public init(name: String, folder: URL, scope: URL) {
    self.name = name
    self.folder = folder
    self.scope = scope
  }

  func withAccess<Value>(_ body: () -> Value) -> Value {
    let end = beginAccess()
    defer { end() }
    return body()
  }

  /// Returns what gives the access back.
  func beginAccess() -> () -> Void {
    let isAccessing = scope.startAccessingSecurityScopedResource()
    return { if isAccessing { scope.stopAccessingSecurityScopedResource() } }
  }
}

/// What the app around the drone screen does with an import.
public struct DroneImportHooks {
  /// Originals have landed, whether or not the import got to its end.
  let onImported: @MainActor (DJIDroneSession.Result, DroneImportDestination) -> Void
  /// Leaves it for the folder under it.
  let onClose: @MainActor () -> Void
  /// Leaves it for the folder it was opened from, or one above it.
  let onOpenFolder: @MainActor (URL) -> Void
  /// Leaves it for the folder the originals are in.
  let onShow: @MainActor (DroneImportDestination) -> Void
  /// Asks for another folder; nil shows the destination as plain text.
  let onChangeDestination: (@MainActor () -> Void)?
  /// Stitches each panorama; nil leaves the button out.
  let onStitch: (@MainActor ([DJIDroneSession.Result.Panorama], DroneImportDestination) -> Void)?

  public init(
    onImported: @escaping @MainActor (DJIDroneSession.Result, DroneImportDestination) -> Void,
    onClose: @escaping @MainActor () -> Void,
    onOpenFolder: @escaping @MainActor (URL) -> Void,
    onShow: @escaping @MainActor (DroneImportDestination) -> Void,
    onChangeDestination: (@MainActor () -> Void)? = nil,
    onStitch: (
      @MainActor ([DJIDroneSession.Result.Panorama], DroneImportDestination) -> Void
    )? = nil
  ) {
    self.onImported = onImported
    self.onClose = onClose
    self.onOpenFolder = onOpenFolder
    self.onShow = onShow
    self.onChangeDestination = onChangeDestination
    self.onStitch = onStitch
  }
}
