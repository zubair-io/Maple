import Foundation

public struct BrowseNavigationTicket: Equatable, Sendable {
  fileprivate let generation: UInt64
}

extension BrowseViewModel {
  /// Marks a navigation whose load starts after a suspension. Any load that
  /// starts on this model meanwhile owns the loading state from then on.
  public func beginNavigation() -> BrowseNavigationTicket {
    BrowseNavigationTicket(generation: loadGeneration)
  }

  /// Ends the loading state of a load that was cancelled before it published,
  /// unless a newer load has started and owns that state now.
  public func finishAbandonedLoad(_ ticket: BrowseNavigationTicket) {
    if ticket.generation == loadGeneration { isLoading = false }
  }
}
