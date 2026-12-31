import Testing

@testable import MapleLibrary

/// #6904: the filter menu's choices and text share one query.
@Suite("Filter menu halves of a browse query")
struct BrowseQueryMenuTests {
  @Test("A choice and the text are read apart")
  func halves() {
    #expect(BrowseQuery.choices(in: "") == [])
    #expect(BrowseQuery.choices(in: "beach flag:pick") == [.picks])
    #expect(BrowseQuery.text(in: "flag:pick beach camera:\"X-T5\"") == "beach camera:\"X-T5\"")
    // A value no preset has stays in the text, where it can be seen.
    #expect(BrowseQuery.choices(in: "rating:3 flag:none") == [])
    #expect(BrowseQuery.text(in: "rating:3 flag:none") == "rating:3 flag:none")
  }

  @Test("Every preset marks itself", arguments: GridFilter.allCases.filter { $0 != .all })
  func presets(filter: GridFilter) {
    #expect(BrowseQuery.choices(in: filter.query) == [filter])
    #expect(BrowseQuery.text(in: filter.query).isEmpty)
    #expect(BrowseQuery.choosing(filter, in: "") == filter.query)
  }

  @Test("Choosing keeps the text, and All clears only the choices")
  func choosing() {
    #expect(BrowseQuery.choosing(.picks, in: "beach") == "beach flag:pick")
    #expect(BrowseQuery.choosing(.edited, in: "beach flag:pick") == "beach edited:yes")
    #expect(BrowseQuery.choosing(.all, in: "beach flag:pick rating:4") == "beach")
    #expect(BrowseQuery.choosing(.rejected, in: "flag:none beach") == "beach flag:reject")
  }

  @Test("Typing keeps the choice, and clearing the text clears only the text")
  func typing() {
    #expect(BrowseQuery.typing("beach", over: "", in: "flag:pick") == "beach flag:pick")
    #expect(BrowseQuery.typing("", over: "beach", in: "beach flag:pick") == "flag:pick")
    #expect(BrowseQuery.typing("beach ", over: "beach", in: "beach") == "beach ")
  }

  @Test("A typed token belongs to the text until it is erased")
  func typedToken() {
    #expect(BrowseQuery.typing("rating:4", over: "", in: "flag:pick") == "rating:4 flag:pick")
    #expect(BrowseQuery.typing("", over: "rating:4", in: "rating:4 flag:pick") == "flag:pick")
    #expect(BrowseQuery.typing("flag:reject", over: "", in: "flag:pick") == "flag:reject")
  }
}
