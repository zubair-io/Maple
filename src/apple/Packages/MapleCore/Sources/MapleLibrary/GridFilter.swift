import Foundation

/// The Show row's presets (All, Picks, Rejected, 4+ stars, Edited). Each is
/// a browse query (#6699); the query is the state, so a preset is "on" when
/// the query is exactly its own.
public enum GridFilter: String, CaseIterable, Sendable {
  case all
  case picks
  case rejected
  case fourStars = "4stars"
  case edited

  /// The one facet the preset sets; nil for All.
  public var token: (facet: BrowseQuery.Facet, value: String)? {
    switch self {
    case .all: nil
    case .picks: (.flag, "pick")
    case .rejected: (.flag, "reject")
    case .fourStars: (.rating, "4")
    case .edited: (.edited, "yes")
    }
  }

  public var query: String {
    token.map { "\($0.facet.rawValue):\($0.value)" } ?? ""
  }

  public var title: String {
    switch self {
    case .all: "All"
    case .picks: "Picks"
    case .rejected: "Rejected"
    case .fourStars: "4+ stars"
    case .edited: "Edited"
    }
  }
}

/// Sidecar facts for one listed asset. A missing sidecar is represented by
/// default culling and `hasEdits == false`, not by an absent dictionary entry.
public struct GridFilterMetadata: Sendable {
  public let culling: CullingState
  public let hasEdits: Bool
  /// The camera's model name from the photo's own metadata; empty if unknown.
  public let camera: String

  public init(culling: CullingState, hasEdits: Bool, camera: String = "") {
    self.culling = culling
    self.hasEdits = hasEdits
    self.camera = camera
  }

  public static func read(
    from store: any SidecarStoreProtocol, camera: String = ""
  ) async throws -> Self {
    let persisted = try await store.loadIfPresent()
    return Self(
      culling: persisted?.1 ?? CullingState(), hasEdits: persisted != nil, camera: camera)
  }
}
