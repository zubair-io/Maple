import MapleCore
import QuartzCore
import SwiftUI
import XCTest

@testable import MapleLibrary
@testable import MapleLibraryUI

/// #6858: a host's header above the Rust grid's tiles, and which grid draws.
@MainActor
final class RustGridHeaderTests: XCTestCase {
  private let viewport = CGSize(width: 400, height: 600)
  private let header = RustGridHeaderLayout(height: 350)

  func testTilesStartBelowTheHeaderAndScrollWithIt() {
    XCTAssertEqual(header.gridOffset(at: 0), -350)
    XCTAssertEqual(header.gridOffset(at: 350), 0)
    XCTAssertEqual(header.gridOffset(at: 500), 150)
    XCTAssertEqual(header.covered(at: 100), 250)
    XCTAssertEqual(header.covered(at: 500), 0)
  }

  func testWithoutAHeaderTheScrollerIsTheGrid() {
    let bare = RustGridHeaderLayout()
    XCTAssertEqual(bare.gridOffset(at: 120), 120)
    XCTAssertEqual(bare.covered(at: 0), 0)
    XCTAssertEqual(bare.contentHeight(grid: 900, bottomInset: 80), 900)
    XCTAssertEqual(bare.contentHeight(grid: 0, bottomInset: 80), 0)
    XCTAssertEqual(bare.offset(from: 120, gridScroll: 40), 40)
  }

  func testContentHoldsTheHeaderAndLeavesRoomForTheBarWithNoPhotos() {
    XCTAssertEqual(header.contentHeight(grid: 900, bottomInset: 80), 1250)
    XCTAssertEqual(header.contentHeight(grid: 0, bottomInset: 80), 430)
  }

  func testAHeaderThatGrowsKeepsThePhotosInPlaceOnceScrolledPast() {
    XCTAssertEqual(header.offset(keeping: 500, newHeight: 400), 550)
    XCTAssertEqual(header.offset(keeping: 500, newHeight: 300), 450)
    XCTAssertEqual(header.offset(keeping: 100, newHeight: 400), 100)
    XCTAssertEqual(RustGridHeaderLayout().offset(keeping: 0, newHeight: 400), 0)
  }

  private func makeFeeder(photos: Int) throws -> RustGridFeeder {
    try makeFeeder(assets(photos))
  }

  private func makeFeeder(_ photos: [AssetRef]) throws -> RustGridFeeder {
    let feeder = RustGridFeeder(provider: .local())
    feeder.setSpacing(RustGridSpacing(columns: 3, gap: 2, padding: 2, radius: 4))
    feeder.bottomInset = 80
    feeder.show(folders: [], photos: photos, source: nil, selectedID: nil)
    feeder.attach(to: CAMetalLayer(), screenSize: CGSize(width: 900, height: 900))
    let grid = try XCTUnwrap(feeder.grid)
    grid.resize(viewport, scale: 2)
    return feeder
  }

  private func assets(_ count: Int) -> [AssetRef] {
    (0..<count).map { AssetRef(url: URL(fileURLWithPath: "/tmp/rust-grid/\($0).dng")) }
  }

  private var tile: CGFloat { (viewport.width - 8) / 3 }

  /// The tile's edges in the viewport, from the layout the feeder was given.
  private func edges(of index: Int, at offset: CGFloat) -> (top: CGFloat, bottom: CGFloat) {
    let top = 2 + CGFloat(index / 3) * (tile + 2) + header.height - offset
    return (top, top + tile)
  }

  func testRevealingAPhotoTheHeaderPushedOffScreenShowsItAboveTheBar() throws {
    let feeder = try makeFeeder(photos: 300)
    let index = 6
    XCTAssertGreaterThan(edges(of: index, at: 0).bottom, viewport.height)
    let move = try XCTUnwrap(feeder.move(under: header, at: 0) { $0.select(index) })
    XCTAssertLessThan(move.offset, header.height, "scrolls no further than it has to")
    let shown = edges(of: index, at: move.offset)
    XCTAssertGreaterThanOrEqual(shown.top, 0)
    XCTAssertEqual(shown.bottom, viewport.height - 80 - 2, accuracy: 0.5)
  }

  func testRevealingAPhotoAlreadyInViewLeavesTheHeader() throws {
    let feeder = try makeFeeder(photos: 300)
    let move = try XCTUnwrap(feeder.move(under: header, at: 0) { $0.select(1) })
    XCTAssertEqual(move, RustGridMove(index: 1, offset: 0))
  }

  func testRevealingTheLastPhotoStaysInsideTheContent() throws {
    let feeder = try makeFeeder(photos: 300)
    let grid = try XCTUnwrap(feeder.grid)
    let end =
      header.contentHeight(grid: grid.contentHeight, bottomInset: 80) - viewport.height
    let move = try XCTUnwrap(feeder.move(under: header, at: 0) { $0.select(299) })
    XCTAssertEqual(move.offset, end, accuracy: 0.5)
  }

  func testRevealingUpwardsFromDeepInTheFolder() throws {
    let feeder = try makeFeeder(photos: 300)
    let grid = try XCTUnwrap(feeder.grid)
    grid.follow(scrollerOffset: header.gridOffset(at: 5_000))
    let move = try XCTUnwrap(feeder.move(under: header, at: 5_000) { $0.select(30) })
    XCTAssertEqual(edges(of: 30, at: move.offset).top, 2, accuracy: 0.5)
  }

  func testAFolderThatSelectsItsFirstPhotoOpensAtTheHeader() throws {
    let feeder = try makeFeeder(photos: 0)
    let photos = assets(300)
    let tall = RustGridHeaderLayout(height: 700)
    feeder.show(folders: [], photos: photos, source: nil, selectedID: photos[0].id)
    XCTAssertEqual(
      feeder.revealSelection(under: tall, at: 0), RustGridMove(index: 0, offset: 0))
    XCTAssertNil(feeder.revealSelection(under: tall, at: 0))
  }

  func testATapFindsThePhotoDrawnUnderThePushedDownTiles() throws {
    let feeder = try makeFeeder(photos: 300)
    let grid = try XCTUnwrap(feeder.grid)
    grid.follow(scrollerOffset: header.gridOffset(at: 100))
    XCTAssertEqual(grid.click(at: CGPoint(x: 20, y: 250 + 20)), 0)
    XCTAssertNil(grid.click(at: CGPoint(x: 20, y: 200)))
  }

  func testTheTopPhotoIsTheOneInTheFirstRowOnScreen() throws {
    let photos = assets(300)
    let feeder = try makeFeeder(photos)
    XCTAssertNil(feeder.topPhotoID)
    let grid = try XCTUnwrap(feeder.grid)
    grid.scroll = 2 + 60 * (tile + 2) + 1
    let index = try XCTUnwrap(photos.firstIndex { $0.id == feeder.topPhotoID })
    XCTAssertEqual(index, 180)
  }

  func testFoldersAboveThePhotosDoNotShiftTheTopPhoto() throws {
    let photos = assets(300)
    let folders = (0..<100).map { URL(fileURLWithPath: "/tmp/rust-grid/folder-\($0)") }
    let feeder = try makeFeeder(photos)
    feeder.show(folders: folders, photos: photos, source: nil, selectedID: nil)
    let grid = try XCTUnwrap(feeder.grid)
    // Two folders across: 50 rows of 64 pt, 4 pt apart, then 12 pt of room.
    let photosTop: CGFloat = 2 + 50 * 68 - 4 + 12
    grid.scroll = photosTop + 30 * (tile + 2) + 5
    XCTAssertEqual(feeder.topPhotoID, photos[90].id)
    grid.scroll = 200
    XCTAssertEqual(feeder.topPhotoID, photos[0].id)
  }

  /// Such as after choosing a filter: the grid starts over, still under the
  /// header.
  func testANewListAtTheTopStaysBelowTheHeader() throws {
    let feeder = RustGridFeeder(provider: .local())
    let frame = CGRect(origin: .zero, size: viewport)
    let level = RustGridLevel(zoom: RustGridSurface.ownZoom) { _ in }
    #if os(macOS)
      let host = RustGridHostView(feeder: feeder, place: RustGridPlace())
      let window = NSWindow(
        contentRect: frame, styleMask: .borderless, backing: .buffered, defer: false)
      window.isReleasedWhenClosed = false
      window.contentView = host
      let layOut = { host.layoutSubtreeIfNeeded() }
      let show = { (photos: [AssetRef]) in
        host.show(
          folders: [], photos: photos, spacing: nil, level: level, source: nil, selectedID: nil,
          listing: 1, colorScheme: .dark)
      }
    #else
      let host = RustGridHostUIView(feeder: feeder, place: RustGridPlace())
      let window = UIWindow(frame: frame)
      host.frame = frame
      window.addSubview(host)
      let layOut = { host.layoutIfNeeded() }
      let show = { (photos: [AssetRef]) in
        host.show(
          folders: [], photos: photos, spacing: nil, level: level, source: nil, selectedID: nil,
          listing: 1, colorScheme: .dark)
      }
    #endif
    defer { host.teardown() }
    host.showHeader(AnyView(Color.red.frame(height: 200)), environment: EnvironmentValues())
    show(assets(300))
    layOut()
    show(assets(40))
    let grid = try XCTUnwrap(feeder.grid)
    XCTAssertNil(grid.click(at: CGPoint(x: 20, y: 100)))
    XCTAssertEqual(grid.click(at: CGPoint(x: 20, y: 220)), 0)
    _ = window
  }

  #if os(iOS)
    func testHoldingAPhotoOffersItsMenuAndAFolderHasNone() throws {
      let feeder = RustGridFeeder(provider: .local())
      let host = RustGridHostUIView(feeder: feeder, place: RustGridPlace())
      defer { host.teardown() }
      let window = UIWindow(frame: CGRect(origin: .zero, size: viewport))
      host.frame = window.bounds
      window.addSubview(host)
      var held: [AssetRef.ID] = []
      host.menuRows = {
        held.append($0.id)
        return [PhotoMenuRow(title: "Rename…", symbol: "pencil", identifier: "rename", action: {})]
      }
      let photos = assets(3)
      host.showHeader(AnyView(Color.red.frame(height: 200)), environment: EnvironmentValues())
      host.show(
        folders: [URL(fileURLWithPath: "/tmp/rust-grid/inside")], photos: photos,
        spacing: RustGridSpacing(columns: nil, gap: 4, padding: 24, radius: 4),
        level: RustGridLevel(zoom: RustGridSurface.ownZoom) { _ in }, source: nil,
        selectedID: nil, listing: 1, colorScheme: .dark)
      host.layoutIfNeeded()
      // The folder is 64 pt tall, 24 pt under the header; photos follow 12 pt below it.
      XCTAssertTrue(host.menuRows(at: CGPoint(x: 40, y: 100)).isEmpty, "the header")
      XCTAssertTrue(host.menuRows(at: CGPoint(x: 40, y: 240)).isEmpty, "the folder")
      XCTAssertTrue(host.menuRows(at: CGPoint(x: 12, y: 320)).isEmpty, "the margin")
      XCTAssertEqual(held, [])
      XCTAssertEqual(host.menuRows(at: CGPoint(x: 40, y: 320)).map(\.title), ["Rename…"])
      XCTAssertEqual(held, [photos[0].id])
    }
  #endif

  func testAPlaceIsUsedOnceAndOnlyInTheSameFolder() {
    let place = RustGridPlace()
    let photo = assets(1)[0].id
    let rest = RustGridPlace.Rest(listing: 4, offset: 900, selectedID: photo)
    place.leave(topPhotoID: photo, rest: rest)
    XCTAssertEqual(place.takeTopPhoto(), photo)
    XCTAssertNil(place.takeTopPhoto())
    XCTAssertEqual(place.takeRest(listing: 4), rest)
    XCTAssertNil(place.takeRest(listing: 4))
    place.leave(topPhotoID: nil, rest: rest)
    XCTAssertNil(place.takeRest(listing: 5))
  }

  func testComingBackDoesNotScrollToAPhotoSelectedBefore() throws {
    let photos = assets(300)
    for (selectedThen, stays) in [(photos[250].id, true), (photos[3].id, false)] {
      let feeder = try makeFeeder(photos)
      feeder.show(folders: [], photos: photos, source: nil, selectedID: photos[250].id)
      feeder.resume(.init(listing: 1, offset: 900, selectedID: selectedThen))
      let move = try XCTUnwrap(feeder.revealSelection(under: header, at: 900))
      XCTAssertEqual(move.index, 250)
      XCTAssertEqual(move.offset == 900, stays)
    }
  }

  func testTheStandardGridStandsInWhileSelecting() {
    let vm = BrowseViewModel()
    XCTAssertTrue(RustGridPreference.drawsGrid(enabled: true, in: vm))
    XCTAssertFalse(RustGridPreference.drawsGrid(enabled: false, in: vm))
    vm.enterSelectMode()
    XCTAssertFalse(RustGridPreference.drawsGrid(enabled: true, in: vm))
    vm.exitSelectMode()
    XCTAssertTrue(RustGridPreference.drawsGrid(enabled: true, in: vm))
  }

  func testTheStandardGridStandsInWhileAPhotoIsRenamed() {
    let vm = BrowseViewModel()
    XCTAssertFalse(RustGridPreference.drawsGrid(enabled: true, in: vm, isRenaming: true))
    XCTAssertTrue(RustGridPreference.drawsGrid(enabled: true, in: vm, isRenaming: false))
  }

  /// A header that emptied as selecting starts would shorten the content, and
  /// the grid would leave a place the reader never saw.
  func testTheRustGridKeepsItsHeaderAsSelectingStarts() {
    var drawn = 0
    let slots = LibraryHostSlots(folderHeader: { _ in
      drawn += 1
      return AnyView(EmptyView())
    })
    let vm = BrowseViewModel()
    vm.currentFolderURL = URL(fileURLWithPath: "/tmp/rust-grid")
    vm.enterSelectMode()
    _ = slots.header(in: vm)
    XCTAssertEqual(drawn, 0)
    _ = slots.header(in: vm, keptWhileSelecting: true)
    XCTAssertEqual(drawn, 1)
  }

  func testChangingTheThemeKeepsTheReadersPlace() throws {
    let feeder = try makeFeeder(assets(300))
    let folders = [URL(fileURLWithPath: "/tmp/rust-grid/inside")]
    feeder.show(folders: folders, photos: assets(300), source: nil, selectedID: nil)
    let grid = try XCTUnwrap(feeder.grid)
    grid.scroll = 900
    feeder.colorScheme = .light
    XCTAssertEqual(grid.scroll, 900)
    XCTAssertNil(feeder.revealSelection(under: header, at: 1250))
  }

  func testAPhotosLibraryKeepsTheStandardGrid() throws {
    XCTAssertFalse(
      RustGridPreference.drawsGrid(
        enabled: true, isSelecting: false, source: try PhotoKitSource()))
  }
}
