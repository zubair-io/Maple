// RustGridHeader.swift — a host app's folder header above the Rust grid's
// tiles (#6858), inside the same native scroller so the two move as one. The
// grid knows nothing of it: it is told the scroller's offset less the
// header's height, and draws its tiles that far down.

import MapleLibrary
import MapleRender
import SwiftUI

/// Where the tiles are while a header of `height` is in the scroller too.
struct RustGridHeaderLayout: Equatable {
  var height: CGFloat = 0

  func gridOffset(at offset: CGFloat) -> CGFloat { offset - height }

  /// How far down the viewport the header pushes the tiles.
  func covered(at offset: CGFloat) -> CGFloat { max(0, height - offset) }

  /// With no tiles the grid has no height, nor the room it keeps below them.
  func contentHeight(grid: CGFloat, bottomInset: CGFloat) -> CGFloat {
    guard height > 0, grid <= 0 else { return height + grid }
    return height + bottomInset
  }

  /// The scroller offset that shows what the grid shows after it scrolled
  /// itself to `gridScroll`, starting from `offset`.
  func offset(from offset: CGFloat, gridScroll: CGFloat) -> CGFloat {
    offset + gridScroll - max(0, gridOffset(at: offset))
  }

  /// The offset that keeps the tiles in place when the header's height becomes
  /// `newHeight`; a reader still at the header stays there.
  func offset(keeping offset: CGFloat, newHeight: CGFloat) -> CGFloat {
    offset > 0 && offset >= height ? offset + newHeight - height : offset
  }
}

/// Holds the host's header in the scroller and measures it at its width.
@MainActor
final class RustGridHeaderHost {
  #if os(macOS)
    private typealias Hosting = NSHostingController<AnyView>
    typealias Container = NSView
  #else
    private typealias Hosting = UIHostingController<AnyView>
    typealias Container = UIView
  #endif

  private(set) var layout = RustGridHeaderLayout()
  private var hosting: Hosting?
  private var width: CGFloat = 0
  /// How far the header is from its place while the grid zooms.
  private var shift: CGFloat = 0
  /// Called when the header's height changed, with the layout it had.
  var onResize: (RustGridHeaderLayout) -> Void = { _ in }

  /// A hosted view starts from an empty environment, so it is handed the one
  /// around the grid.
  func show(_ header: AnyView?, environment: EnvironmentValues, in container: Container) {
    guard let header else { return remove() }
    let content = AnyView(
      header
        .frame(maxWidth: .infinity, alignment: .leading)
        .fixedSize(horizontal: false, vertical: true)
        .onGeometryChange(for: CGFloat.self) {
          $0.size.height
        } action: { [weak self] height in
          self?.setHeight(height)
        }
        // Keeps the header at its top while its height is catching up.
        .frame(maxHeight: .infinity, alignment: .top)
        .environment(\.self, environment)
    )
    if let hosting {
      hosting.rootView = content
    } else {
      install(Hosting(rootView: content), in: container)
    }
  }

  /// Draws the header with the first row of tiles while the grid zooms, and
  /// in its place in the scroller otherwise.
  func follow(_ grid: RustGridSurface, scrollerOffset: CGFloat) {
    let newShift =
      grid.isZooming ? layout.gridOffset(at: scrollerOffset) - grid.visualOffset : 0
    guard newShift != shift else { return }
    shift = newShift
    hosting?.view.frame.origin.y = newShift
  }

  func setWidth(_ newWidth: CGFloat) {
    guard newWidth != width else { return }
    width = newWidth
    measure()
  }

  func remove() {
    guard let hosting else { return }
    self.hosting = nil
    #if os(iOS)
      hosting.willMove(toParent: nil)
    #endif
    hosting.view.removeFromSuperview()
    hosting.removeFromParent()
    resize(to: 0)
  }

  private func install(_ controller: Hosting, in container: Container) {
    controller.sizingOptions = []
    controller.safeAreaRegions = []
    #if os(iOS)
      controller.view.backgroundColor = .clear
    #endif
    container.addSubview(controller.view)
    hosting = controller
    #if os(iOS)
      join(container)
    #endif
    measure()
  }

  private func measure() {
    guard let hosting, width > 0 else { return }
    setHeight(hosting.sizeThatFits(in: CGSize(width: width, height: 0)).height)
  }

  private func setHeight(_ height: CGFloat) {
    guard let hosting, width > 0, height.isFinite else { return }
    let rounded = height.rounded(.up)
    hosting.view.frame = CGRect(x: 0, y: shift, width: width, height: rounded)
    resize(to: rounded)
  }

  private func resize(to height: CGFloat) {
    let old = layout
    layout.height = height
    if layout != old { onResize(old) }
  }

  #if os(iOS)
    /// Whether a view is part of the header, whose controls take their own taps.
    func contains(_ view: UIView?) -> Bool {
      guard let view, let hosting else { return false }
      return view.isDescendant(of: hosting.view)
    }

    /// Menus and sheets the header opens need its controller in the screen's
    /// own, which is only known once the grid is in a window.
    func join(_ container: UIView) {
      guard let hosting, container.window != nil else { return }
      let responders = sequence(first: container as UIResponder, next: \.next)
      guard let parent = responders.lazy.compactMap({ $0 as? UIViewController }).first,
        parent !== hosting.parent
      else { return }
      hosting.willMove(toParent: nil)
      hosting.removeFromParent()
      parent.addChild(hosting)
      hosting.didMove(toParent: parent)
    }
  #endif
}

/// Where the reader is in the Rust grid, kept while the standard grid stands
/// in for it.
@MainActor
final class RustGridPlace {
  struct Rest: Equatable {
    var listing: UInt64
    var offset: CGFloat
    var selectedID: AssetRef.ID?
  }

  private var topPhotoID: AssetRef.ID?
  private var rest: Rest?

  func leave(topPhotoID: AssetRef.ID?, rest: Rest) {
    self.topPhotoID = topPhotoID
    self.rest = rest
  }

  /// The photo the standard grid starts at, once; nil at the top.
  func takeTopPhoto() -> AssetRef.ID? {
    defer { topPhotoID = nil }
    return topPhotoID
  }

  /// Where the grid was left, once, unless another folder has loaded.
  func takeRest(listing: UInt64) -> Rest? {
    defer { rest = nil }
    return rest.flatMap { $0.listing == listing ? $0 : nil }
  }
}

extension RustGridPreference {
  /// Photos libraries page in as the standard grid's cells appear, and only
  /// the standard grid can check photos or hold a field for a new name.
  @MainActor
  static func drawsGrid(
    enabled: Bool, in vm: BrowseViewModel, isRenaming: Bool = false
  ) -> Bool {
    !isRenaming
      && drawsGrid(enabled: enabled, isSelecting: vm.isSelecting, source: vm.currentSource)
  }

  static func drawsGrid(
    enabled: Bool, isSelecting: Bool, source: (any ImageSource)?
  ) -> Bool {
    enabled && !isSelecting && !(source is PhotoKitSource)
  }
}
