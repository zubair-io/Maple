import MapleCore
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
}
