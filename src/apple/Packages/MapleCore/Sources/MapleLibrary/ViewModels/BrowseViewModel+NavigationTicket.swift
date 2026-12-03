import Foundation

public struct BrowseNavigationTicket: Equatable, Sendable {
  fileprivate let navigation: UInt64
  fileprivate let generation: UInt64
}

extension BrowseViewModel {
  /// Marks a navigation whose load starts after a suspension. Any load that
  /// starts on this model meanwhile owns the loading state from then on.
  public func beginNavigation() -> BrowseNavigationTicket {
    pendingNavigation &+= 1
    return BrowseNavigationTicket(navigation: pendingNavigation, generation: loadGeneration)
  }

  /// Whether a navigation that waited may still start its load: no later
  /// navigation has begun and no load has started on this model since the
  /// ticket was taken. The load that was already running is left in charge.
  public func isCurrent(_ ticket: BrowseNavigationTicket) -> Bool {
    ticket.navigation == pendingNavigation && ticket.generation == loadGeneration
  }

  /// Ends the loading state of a load that was cancelled before it published,
  /// unless a newer load has started and owns that state now.
  public func finishAbandonedLoad(_ ticket: BrowseNavigationTicket) {
    if ticket.generation == loadGeneration { isLoading = false }
  }
}
