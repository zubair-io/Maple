import MapleCore
import SwiftUI
import XCTest

@testable import MapleLibrary
@testable import MapleLibraryUI

/// #6904: the phone grid's filter button and the text field in its menu.
@MainActor
final class GridFilterMenuTests: XCTestCase {
  private var kept: String?

  override func setUp() async throws {
    kept = UserDefaults.standard.string(forKey: "browse.query")
  }

  override func tearDown() async throws {
    UserDefaults.standard.set(kept, forKey: "browse.query")
  }

  private func browsing(_ query: String) -> BrowseViewModel {
    let vm = BrowseViewModel()
    vm.assets = [AssetRef(url: URL(fileURLWithPath: "/tmp/filter-menu/beach.dng"))]
    vm.setQuery(query)
    return vm
  }

  func testTheButtonSaysWhatIsOn() {
    XCTAssertEqual(GridFilterButton.label(for: ""), "Filter")
    XCTAssertEqual(GridFilterButton.label(for: "flag:pick"), "Filter, Picks")
    XCTAssertEqual(GridFilterButton.label(for: "beach rating:4"), "Filter, 4+ stars, beach")
  }

  func testTheFieldHoldsOnlyTheText() {
    let vm = browsing("beach flag:pick")
    let field = BrowseFilterState(keepsChoices: true)
    field.show(vm.query)
    XCTAssertEqual(field.text, "beach")

    field.text = "harbor"
    field.apply(to: vm)
    XCTAssertEqual(vm.query, "harbor flag:pick")

    field.text = ""
    field.apply(to: vm)
    XCTAssertEqual(vm.query, "flag:pick")
  }

  func testAChoiceMadeWhileTypingKeepsTheText() {
    let vm = browsing("")
    let field = BrowseFilterState(keepsChoices: true)
    field.show(vm.query)
    field.text = "beach "
    vm.setQuery(BrowseQuery.choosing(.picks, in: field.typed(in: vm.query)))
    field.follow(vm.query)
    XCTAssertEqual(vm.query, "beach flag:pick")
    XCTAssertEqual(field.text, "beach ", "the space being typed stays")
  }

  func testATypedTokenLeavesTheFieldWhenAnotherChoiceReplacesIt() {
    let vm = browsing("")
    let field = BrowseFilterState(keepsChoices: true)
    field.text = "rating:4"
    field.apply(to: vm)
    field.follow(vm.query)
    XCTAssertEqual(field.text, "rating:4")
    XCTAssertEqual(BrowseQuery.choices(in: vm.query), [.fourStars])

    vm.setQuery(BrowseQuery.choosing(.all, in: field.typed(in: vm.query)))
    field.follow(vm.query)
    XCTAssertEqual(vm.query, "")
    XCTAssertEqual(field.text, "")
  }

  func testTheHeadsFieldStillHoldsTheWholeQuery() {
    let vm = browsing("beach flag:pick")
    let field = BrowseFilterState()
    field.show(vm.query)
    XCTAssertEqual(field.text, "beach flag:pick")
    field.text = "flag:reject"
    field.apply(to: vm)
    XCTAssertEqual(vm.query, "flag:reject")
  }

  func testThePhotoCountSaysHowManyTheFilterShows() {
    XCTAssertEqual(GridPhotoCount.line(shown: 1, of: 1), "1 photo")
    XCTAssertEqual(GridPhotoCount.line(shown: 48, of: 48), "48 photos")
    XCTAssertEqual(GridPhotoCount.line(shown: 7, of: 48), "7 of 48 photos")
  }

  func testTheFirstRowSharesTheButtonsLineAndTheRestIsFullWidth() {
    let room = GridFilterRoom(button: CGSize(width: 60, height: 68))
    let name: (CGFloat) -> CGSize = { CGSize(width: $0, height: 48) }
    let longName: (CGFloat) -> CGSize = { CGSize(width: $0, height: 100) }
    let covers: (CGFloat) -> CGSize = { CGSize(width: $0, height: 320) }

    XCTAssertEqual(
      room.frames(of: [name, covers], width: 400),
      [
        CGRect(x: 60, y: 10, width: 340, height: 48),
        CGRect(x: 0, y: 68, width: 400, height: 320),
      ])
    XCTAssertEqual(
      room.frames(of: [longName, covers], width: 400).last?.minY, 100,
      "a taller name keeps its own height, with no empty row above it")
    XCTAssertEqual(
      GridFilterRoom().frames(of: [name, covers], width: 400).first,
      CGRect(x: 0, y: 0, width: 400, height: 48), "no button, no room")
  }

  func testAHostsHeaderIsLaidOutRowByRow() {
    func height(@ViewBuilder _ rows: () -> some View) -> CGFloat {
      let layout = GridFilterRoom(button: CGSize(width: 60, height: 68)) { rows() }
      return ImageRenderer(content: layout.frame(width: 400)).cgImage.map { CGFloat($0.height) }
        ?? 0
    }
    XCTAssertEqual(height { Color.red.frame(height: 20) }, 68)
    XCTAssertEqual(
      height {
        AnyView(
          Group {
            Color.red.frame(height: 20)
            Color.blue.frame(height: 50)
          })
      }, 118, "a type-erased header's rows count one by one")
  }
}
