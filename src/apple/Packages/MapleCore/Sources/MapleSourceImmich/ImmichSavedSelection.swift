import Foundation

/// An Immich timeline or album as a saved host selection: the kind Maple
/// files it under and the JSON it keeps. The API key is in Keychain.
public struct ImmichSavedSelection: Codable, Equatable, Sendable {
  public static let kind = "immich"

  public let server: URL
  public let scope: ImmichSource.Scope

  public init(server: URL, scope: ImmichSource.Scope) {
    self.server = server
    self.scope = scope
  }

  public init?(payload: Data) {
    guard let saved = try? JSONDecoder().decode(ImmichSavedSelection.self, from: payload) else {
      return nil
    }
    self = saved
  }

  public var payload: Data? {
    try? JSONEncoder().encode(self)
  }
}
