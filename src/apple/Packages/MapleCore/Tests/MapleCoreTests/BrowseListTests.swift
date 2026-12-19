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

  @Test func anOpenPhotosSaveShowsOnceItsDateIsRead() async throws {
    let directory = FileManager.default.temporaryDirectory
      .appendingPathComponent("list-\(UUID().uuidString)", isDirectory: true)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let photo = directory.appendingPathComponent("a.jpg")
    try Data(count: 10).write(to: photo)
    let asset = AssetRef(url: photo)
    let browse = BrowseViewModel()
    browse.assets = [asset]
    browse.gridFilterMetadata = [
      asset.id: GridFilterMetadata(culling: CullingState(), hasEdits: false)
    ]
    browse.listingFileFacts = [
      asset.id: ListingFileFacts(id: asset.id, bytes: 10, changed: nil, captured: nil)
    ]
    let sessions = [asset.id: EditSession(asset: asset)]
    let before = browse.openPhotosSaveKey(sessions)
    #expect(!browse.listRow(for: asset, sessions: sessions).edited)

    try Data("<x/>".utf8).write(to: SidecarPath.sidecarURL(for: photo))
    #expect(browse.openPhotosSaveKey(sessions) != before)
    await browse.refreshChangedDates(of: sessions.keys)
    let saved = browse.listRow(for: asset, sessions: sessions)
    #expect(saved.edited)
    #expect(!saved.changed.isEmpty)
  }
}
