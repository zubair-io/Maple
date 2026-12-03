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
  ///
  /// The answer holds only until the next suspension. Check it on the main
  /// actor and start the load in the same synchronous step, with no `await`
  /// in between, or another navigation can begin in the gap:
  ///
  /// ```swift
  /// let ticket = browse.beginNavigation()
  /// await signIn()
  /// guard browse.isCurrent(ticket) else { return }
  /// await browse.loadHostListing(from: source) { … }  // starts before it suspends
  /// ```
  ///
  /// A navigation that gives up instead of loading calls
  /// `finishAbandonedLoad(_:)` with its ticket.
  public func isCurrent(_ ticket: BrowseNavigationTicket) -> Bool {
    ticket.navigation == pendingNavigation && ticket.generation == loadGeneration
  }

  /// Ends the loading state of a load that was cancelled before it published,
  /// or of a navigation that gave up before starting its load. It does
  /// nothing once the ticket is no longer current: a later navigation or a
  /// newer load owns the loading state then.
  public func finishAbandonedLoad(_ ticket: BrowseNavigationTicket) {
    if isCurrent(ticket) { isLoading = false }
  }
}
