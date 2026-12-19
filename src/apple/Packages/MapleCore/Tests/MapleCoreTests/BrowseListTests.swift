import Foundation
import Testing

@testable import MapleCore
@testable import MapleLibrary

/// The Mac List (#6742): the layout is kept with the folder's arrangement,
/// and each row reads its kind, culling and edit state.
@MainActor
@Suite struct BrowseListTests {
  @Test func storedArrangementsWithoutALayoutReadAsGrids() throws {
    let stored = Data(#"{"sort":"name","ascending":false,"grouping":"camera","size":"large"}"#.utf8)
    let arrangement = try JSONDecoder().decode(BrowseArrangement.self, from: stored)
    #expect(
      arrangement
        == BrowseArrangement(sort: .name, ascending: false, grouping: .camera, size: .large))
    #expect(arrangement.layout == .grid)
  }

  @Test func theLayoutSurvivesOtherChoicesAndARoundTrip() throws {
    let list = BrowseArrangement.standard.laidOut(as: .list)
    let changed = list.sorting(by: .name).grouping(by: .nothing).sized(.small)
    #expect(changed.layout == .list)
    let stored = try JSONEncoder().encode(changed)
    #expect(try JSONDecoder().decode(BrowseArrangement.self, from: stored) == changed)
  }

  @Test func theListNeedsSidecarFacts() {
    let browse = BrowseViewModel()
    browse.currentFolderURL = FileManager.default.temporaryDirectory
    #expect(!browse.arrangementNeedsFacts)
    browse.setArrangement(browse.arrangement.laidOut(as: .list))
    #expect(browse.arrangementNeedsFacts)
    browse.setArrangement(browse.arrangement.laidOut(as: .grid))
  }

  @Test(arguments: [
    ("DSCF4111.RAF", "RAW · RAF"), ("IMG_1.HEIC", "HEIC"), ("a.jpeg", "JPEG"), ("b.png", "PNG"),
  ])
  func kindWords(name: String, word: String) {
    let asset = AssetRef(url: URL(fileURLWithPath: "/photos/\(name)"))
    #expect(BrowseViewModel.kindWord(of: asset) == word)
  }

  @Test func aRowReadsTheFilterFacts() {
    let browse = BrowseViewModel()
    let asset = AssetRef(url: URL(fileURLWithPath: "/photos/DSCF4140.RAF"))
    browse.assets = [asset]
    browse.gridFilterMetadata = [
      asset.id: GridFilterMetadata(
        culling: CullingState(stars: 4, flag: .pick), hasEdits: true)
    ]
    let row = browse.listRow(for: asset, sessions: [:])
    #expect(row.name == "DSCF4140.RAF")
    #expect(row.flag == .pick)
    #expect(row.stars == 4)
    #expect(row.edited)
    #expect(row.changed.isEmpty)
  }
}
