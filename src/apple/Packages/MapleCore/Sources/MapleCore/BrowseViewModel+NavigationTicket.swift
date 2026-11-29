import Foundation

public struct BrowseNavigationTicket: Equatable, Sendable {
  fileprivate let navigation: UInt64
  fileprivate let generation: UInt64
}

extension BrowseViewModel {
  /// Marks a navigation that suspends before its load starts, such as a
  /// cloud folder waiting on sign-in or LAN discovery. A later ticket, or
  /// any load that starts on this model meanwhile, makes it stale. The load
  /// already running is left alone: it keeps the grid if this navigation
  /// never starts (sign-in dismissed).
  public func beginNavigation() -> BrowseNavigationTicket {
    pendingNavigation &+= 1
    return BrowseNavigationTicket(navigation: pendingNavigation, generation: loadGeneration)
  }

  public func isCurrent(_ ticket: BrowseNavigationTicket) -> Bool {
    ticket.navigation == pendingNavigation && ticket.generation == loadGeneration
  }

  /// Ends the loading state of a load that was cancelled before it published,
  /// unless a newer load has started and owns that state now. Only a load that
  /// really starts bumps the load generation; a later navigation that returns
  /// before loading anything (a cloud folder waiting on sign-in) owns nothing.
  public func finishAbandonedLoad(_ ticket: BrowseNavigationTicket) {
    if ticket.generation == loadGeneration { isLoading = false }
  }
}
