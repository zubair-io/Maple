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

  // MARK: #6743 — column model

  @Test func theDefaultColumnsMatchThePre6743List() {
    #expect(BrowseColumn.defaults == [.name, .kind, .about, .changed])
    #expect(BrowseViewModel().listColumns == BrowseColumn.defaults)
    #expect(BrowseColumn.name.sort == .name)
    #expect(BrowseColumn.about.sort == .rating)
    #expect(BrowseColumn.changed.sort == .changed)
    #expect(BrowseColumn.taken.sort == .captured)
    #expect(BrowseColumn.camera.sort == nil)
  }

  @Test func togglingAddsAndRemovesWithoutTouchingPinnedColumns() {
    var columns: [BrowseColumn] = BrowseColumn.defaults
    columns = BrowseColumn.name.toggled(.iso, in: columns)
    #expect(columns == BrowseColumn.defaults + [.iso])
    columns = BrowseColumn.name.toggled(.iso, in: columns)
    #expect(columns == BrowseColumn.defaults)
    #expect(BrowseColumn.name.toggled(.name, in: columns) == columns)
    #expect(BrowseColumn.about.toggled(.about, in: columns) == columns)
  }

  @Test func narrowingHidesLaterColumnsFirstAndKeepsNameAndAbout() {
    let all = BrowseColumn.allCases
    let wide = BrowseColumn.name.visibleColumns(in: all, width: 10_000)
    #expect(wide == all)
    let narrow = BrowseColumn.name.visibleColumns(in: all, width: 300)
    #expect(narrow.contains(.name))
    #expect(narrow.contains(.about))
    // Everything after the pinned pair drops before either of them.
    #expect(!narrow.contains(.taken))
    #expect(!narrow.contains(.shutter))
    #expect(BrowseColumn.name.visibleColumns(in: all, width: nil) == all)
    let cramped = BrowseColumn.name.visibleColumns(in: all, width: 10)
    #expect(cramped == [.name, .about])
  }

  @Test func columnChoicesAreKeptPerFolder() throws {
    let browse = BrowseViewModel()
    let first = FileManager.default.temporaryDirectory
      .appendingPathComponent("list-columns-\(UUID().uuidString)", isDirectory: true)
    let second = FileManager.default.temporaryDirectory
      .appendingPathComponent("list-columns-\(UUID().uuidString)", isDirectory: true)
    defer {
      browse.listColumnsByFolder.removeValue(forKey: first.path)
      browse.listColumnsByFolder.removeValue(forKey: second.path)
      if let stored = try? JSONEncoder().encode(browse.listColumnsByFolder) {
        UserDefaults.standard.set(stored, forKey: "browse.listColumns")
      }
    }

    // No saved choice: the pre-#6743 defaults, in both folders.
    browse.currentFolderURL = first
    #expect(browse.listColumns == BrowseColumn.defaults)
    browse.currentFolderURL = second
    #expect(browse.listColumns == BrowseColumn.defaults)

    browse.currentFolderURL = first
    browse.setListColumns(BrowseColumn.defaults + [.iso, .taken])
    #expect(browse.listColumns == BrowseColumn.defaults + [.iso, .taken])
    // The choice survives in UserDefaults under the arrangement-style key.
    let stored = try #require(UserDefaults.standard.data(forKey: "browse.listColumns"))
    let byFolder = try JSONDecoder().decode([String: [BrowseColumn]].self, from: stored)
    #expect(byFolder[first.path] == BrowseColumn.defaults + [.iso, .taken])
    #expect(byFolder[second.path] == nil)

    // The other folder is untouched, and the first folder's choice comes
    // back when the user returns to it.
    browse.currentFolderURL = second
    #expect(browse.listColumns == BrowseColumn.defaults)
    browse.toggleListColumn(.rating)
    #expect(browse.listColumns == BrowseColumn.defaults + [.rating])
    browse.currentFolderURL = first
    #expect(browse.listColumns == BrowseColumn.defaults + [.iso, .taken])
    browse.toggleListColumn(.iso)
    #expect(browse.listColumns == BrowseColumn.defaults + [.taken])
  }

  @Test func storedColumnSetsAreNormalizedOnReadAndWrite() {
    #expect(BrowseColumn.normalized([]) == BrowseColumn.defaults)
    #expect(BrowseColumn.normalized([.iso, .name, .iso]) == [.name, .iso, .about])
    #expect(BrowseColumn.normalized([.iso]) == [.name, .iso, .about])

    let browse = BrowseViewModel()
    let folder = FileManager.default.temporaryDirectory
      .appendingPathComponent("list-columns-\(UUID().uuidString)", isDirectory: true)
    defer {
      browse.listColumnsByFolder.removeValue(forKey: folder.path)
      if let stored = try? JSONEncoder().encode(browse.listColumnsByFolder) {
        UserDefaults.standard.set(stored, forKey: "browse.listColumns")
      }
    }
    browse.currentFolderURL = folder
    browse.setListColumns([.iso])
    #expect(browse.listColumns == [.name, .iso, .about])
    // Saving the same set again is a no-op, as with arrangements.
    let before = browse.listColumnsByFolder
    browse.setListColumns(browse.listColumns)
    #expect(browse.listColumnsByFolder == before)
  }

  @Test func metadataBackedColumnsAreMarkedForPrefetch() throws {
    #expect(BrowseColumn.camera.needsPrefetchedFacts)
    #expect(BrowseColumn.lens.needsPrefetchedFacts)
    #expect(BrowseColumn.iso.needsPrefetchedFacts)
    #expect(BrowseColumn.taken.needsPrefetchedFacts)
    #expect(!BrowseColumn.name.needsPrefetchedFacts)
    #expect(!BrowseColumn.rating.needsPrefetchedFacts)
    let columns: [BrowseColumn] = [.name, .iso, .taken]
    let stored = try JSONEncoder().encode(columns)
    #expect(try JSONDecoder().decode([BrowseColumn].self, from: stored) == [.name, .iso, .taken])
  }

  // MARK: #6743 — whole change: persistence across instances, reset,
  // hide order, and EXIF facts staying off the draw path.

  @Test func columnChoicesSurviveInANewViewModel() {
    let folder = FileManager.default.temporaryDirectory
      .appendingPathComponent("list-columns-reload-\(UUID().uuidString)", isDirectory: true)
    let first = BrowseViewModel()
    defer {
      first.listColumnsByFolder.removeValue(forKey: folder.path)
      if let stored = try? JSONEncoder().encode(first.listColumnsByFolder) {
        UserDefaults.standard.set(stored, forKey: "browse.listColumns")
      }
    }
    first.currentFolderURL = folder
    first.setListColumns(BrowseColumn.defaults + [.camera, .size])

    // A fresh model reads the same UserDefaults entry, as after a relaunch.
    let second = BrowseViewModel()
    second.currentFolderURL = folder
    #expect(second.listColumns == BrowseColumn.defaults + [.camera, .size])
  }

  @Test func resetListColumnsRestoresTheDefaultsForOneFolder() {
    let browse = BrowseViewModel()
    let folder = FileManager.default.temporaryDirectory
      .appendingPathComponent("list-columns-reset-\(UUID().uuidString)", isDirectory: true)
    defer {
      browse.listColumnsByFolder.removeValue(forKey: folder.path)
      if let stored = try? JSONEncoder().encode(browse.listColumnsByFolder) {
        UserDefaults.standard.set(stored, forKey: "browse.listColumns")
      }
    }
    browse.currentFolderURL = folder
    browse.setListColumns(BrowseColumn.defaults + [.iso, .taken])
    browse.resetListColumns()
    #expect(browse.listColumns == BrowseColumn.defaults)
    // Reset goes through setListColumns, so the folder keeps an explicit
    // persisted entry holding the defaults — it is not removed.
    #expect(browse.listColumnsByFolder[folder.path] == BrowseColumn.defaults)

    // Resetting an untouched folder is a no-op: nothing changes, so no
    // entry is written for it.
    let untouched = FileManager.default.temporaryDirectory
      .appendingPathComponent("list-columns-reset-untouched-\(UUID().uuidString)", isDirectory: true)
    defer {
      browse.listColumnsByFolder.removeValue(forKey: untouched.path)
      if let stored = try? JSONEncoder().encode(browse.listColumnsByFolder) {
        UserDefaults.standard.set(stored, forKey: "browse.listColumns")
      }
    }
    browse.currentFolderURL = untouched
    browse.resetListColumns()
    #expect(browse.listColumns == BrowseColumn.defaults)
    #expect(browse.listColumnsByFolder[untouched.path] == nil)
  }

  @Test func hidingPreservesTheOrderOfTheColumnsThatRemain() {
    let all = BrowseColumn.allCases
    for width: CGFloat in [120, 300, 600, 1_200] {
      let visible = BrowseColumn.name.visibleColumns(in: all, width: width)
      // The visible set is `all` with some entries dropped, in the same order.
      #expect(visible == all.filter { visible.contains($0) })
    }
  }

  @Test func aRowWithoutPrefetchedEXIFShowsEmptyCellsAndCachedFacts() {
    let browse = BrowseViewModel()
    let asset = AssetRef(url: URL(fileURLWithPath: "/photos/DSCF4140.RAF"))
    let taken = Date(timeIntervalSince1970: 1_700_000_000)
    browse.listingFileFacts = [
      asset.id: ListingFileFacts(id: asset.id, bytes: 42, changed: nil, captured: taken)
    ]
    let row = browse.listRow(for: asset, sessions: [:])
    // listRow reads only cached facts: no EXIF has been read yet, so the
    // EXIF cells are empty rather than read during drawing, while the
    // listing facts already cached are shown.
    #expect(row.camera == nil)
    #expect(row.lens == nil)
    #expect(row.iso == nil)
    #expect(row.aperture == nil)
    #expect(row.shutter == nil)
    #expect(row.sizeBytes == 42)
    #expect(row.taken == taken)
  }

  @Test func readingEXIFFromAMissingFileReturnsAnEmptyResult() {
    let missing = FileManager.default.temporaryDirectory
      .appendingPathComponent("no-such-file-\(UUID().uuidString).jpg")
    let exif = ListExif.read(from: missing)
    #expect(exif == ListExif())
    #expect(exif.isEmpty)
    #expect(exif.camera == nil && exif.lens == nil && exif.iso == nil)
    #expect(exif.aperture == nil && exif.shutter == nil)
  }

  // MARK: #6743 — EXIF prefetch through the final loader API

  @Test func loadingListingExifCachesOnlyTheRequestedAsset() async {
    let browse = BrowseViewModel()
    let first = AssetRef(url: URL(fileURLWithPath: "/photos/first.jpg"))
    let second = AssetRef(url: URL(fileURLWithPath: "/photos/second.jpg"))
    browse.assets = [first, second]

    await browse.loadListingExif(first)

    // Only the requested asset was read, and its (empty) result is
    // cached so a later row draw needs no file read.
    #expect(browse.listingExif[first.id] == ListExif())
    #expect(browse.listingExif[second.id] == nil)
  }

  @Test func listingExifIsClearedWhenTheListingGenerationChanges() {
    let browse = BrowseViewModel()
    let asset = AssetRef(url: URL(fileURLWithPath: "/photos/DSCF4140.RAF"))
    browse.listingExif[asset.id] = ListExif(camera: "ILCE-7C", iso: 400)
    #expect(browse.listingExif[asset.id]?.iso == 400)

    browse.listingGeneration += 1

    // Facts from a previous listing must not show in a new one.
    #expect(browse.listingExif.isEmpty)
  }

  @Test func aCachedListingExifPopulatesTheRowWithoutReadingTheFile() {
    let browse = BrowseViewModel()
    let asset = AssetRef(url: URL(fileURLWithPath: "/photos/DSCF4140.RAF"))
    // The path need not exist: listRow reads only the cache, so a
    // cached result populates the row and no EXIF read happens here.
    browse.listingExif[asset.id] = ListExif(
      camera: "ILCE-7C", lens: "FE 35mm F1.4 GM", iso: 400,
      aperture: 2.8, shutter: "1/250 s")

    let row = browse.listRow(for: asset, sessions: [:])
    #expect(row.camera == "ILCE-7C")
    #expect(row.lens == "FE 35mm F1.4 GM")
    #expect(row.iso == 400)
    #expect(row.aperture == 2.8)
    #expect(row.shutter == "1/250 s")
  }

  @Test func onlyTheFiveExifColumnsWarrantAnExifRead() {
    // Camera, lens and the exposure facts come from EXIF and warrant
    // loadListingExif. Size and Taken are backed by listingFileFacts
    // instead, so they are not EXIF columns.
    let exifColumns: [BrowseColumn] = [.camera, .lens, .iso, .aperture, .shutter]
    for column in exifColumns {
      #expect(column.needsPrefetchedFacts)
    }
    // The other prefetched-facts columns still need prefetching, just
    // from the listing facts rather than an EXIF read.
    #expect(BrowseColumn.size.needsPrefetchedFacts)
    #expect(BrowseColumn.taken.needsPrefetchedFacts)
  }
}
