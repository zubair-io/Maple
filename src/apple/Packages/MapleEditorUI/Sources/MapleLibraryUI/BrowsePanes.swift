import CoreGraphics

/// The sidebar and the Info pane around the photos. On an upright iPad the two
/// together leave the photos one thin column, so opening one closes the other.
/// Turning the iPad or narrowing the window with both open closes Info.
struct BrowsePanes: Equatable {
  enum Pane { case sidebar, info }

  static let leastPhotoWidth: CGFloat = 420

  let showsInfo: Bool
  let showsSidebar: Bool
  let isCramped: Bool

  init(showsInfo: Bool, showsSidebar: Bool, photoWidth: CGFloat) {
    self.showsInfo = showsInfo
    self.showsSidebar = showsSidebar
    self.isCramped = photoWidth < Self.leastPhotoWidth
  }

  func paneToClose(after old: BrowsePanes) -> Pane? {
    guard showsInfo, showsSidebar, isCramped else { return nil }
    return old.showsInfo ? .info : .sidebar
  }
}
