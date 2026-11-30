import Foundation

/// One half of an Apple Live Photo pair in a folder listing: this entry's role
/// and the filename of the other half in the same folder.
public struct LivePhotoLink: Hashable, Sendable {
  public enum Role: String, Hashable, Sendable {
    case still
    case clip
  }

  public let role: Role
  public let partner: String

  public init(role: Role, partner: String) {
    self.role = role
    self.partner = partner
  }
}
