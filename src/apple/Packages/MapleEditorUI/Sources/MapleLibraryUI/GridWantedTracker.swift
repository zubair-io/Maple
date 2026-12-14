// GridWantedTracker.swift — tells `ThumbnailWantedSet` which photos one grid
// shows (#6464).
//
// A `LazyVGrid` builds only the cells on and just around the screen, so the
// cells that have appeared and not yet disappeared are the grid's shown set.
// Appear and disappear events of one scroll frame are folded into a single
// publish on the next main-queue turn, ranked in the grid's own order.

import Foundation
import MapleLibrary

@MainActor
final class GridWantedTracker<Element: Identifiable> {
  private struct Shown {
    let item: ThumbnailWantedSet.Item
    let order: Int
  }

  let viewID = UUID()
  private var shown: [Element.ID: Shown] = [:]
  private var publishScheduled = false
  private var order = DataOrder<Element>()

  func appeared(_ element: Element.ID, item: ThumbnailWantedSet.Item, in data: [Element]) {
    shown[element] = Shown(item: item, order: order.index(of: element, in: data))
    schedulePublish()
  }

  func disappeared(_ element: Element.ID) {
    guard shown.removeValue(forKey: element) != nil else { return }
    schedulePublish()
  }

  func gridDisappeared() {
    shown = [:]
    ThumbnailWantedSet.shared.drop(view: viewID)
  }

  private func schedulePublish() {
    guard !publishScheduled else { return }
    publishScheduled = true
    Task { @MainActor [weak self] in self?.publish() }
  }

  private func publish() {
    publishScheduled = false
    let ranked = shown.values.sorted { $0.order < $1.order }.map(\.item)
    ThumbnailWantedSet.shared.publish(ranked, for: viewID)
  }

  deinit {
    ThumbnailWantedSet.shared.drop(view: viewID)
  }
}

/// Element positions in the grid's data, rebuilt only when the data's count or
/// ends change. A reorder that keeps both ends only misorders decode slots; it
/// never changes which tiles are kept.
struct DataOrder<Element: Identifiable> {
  private var positions: [Element.ID: Int] = [:]
  private var signature: (count: Int, first: Element.ID?, last: Element.ID?) = (0, nil, nil)

  mutating func index(of element: Element.ID, in data: [Element]) -> Int {
    let current = (count: data.count, first: data.first?.id, last: data.last?.id)
    if current.count != signature.count || current.first != signature.first
      || current.last != signature.last
    {
      positions = Dictionary(
        data.enumerated().map { ($1.id, $0) }, uniquingKeysWith: { first, _ in first })
      signature = current
    }
    return positions[element] ?? Int.max
  }
}
