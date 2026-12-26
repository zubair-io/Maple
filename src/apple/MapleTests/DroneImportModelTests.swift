#if os(iOS)

  import MapleCore
  import XCTest

  @testable import Maple
  @testable import MapleDJI
  @testable import MapleDroneUI

  @MainActor
  final class DroneImportModelTests: XCTestCase {
    private var folder: URL!
    private var landed: [DJIDroneSession.Result] = []

    override func setUp() async throws {
      folder = URL.temporaryDirectory.appending(path: UUID().uuidString)
      try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
      landed = []
    }

    override func tearDown() async throws { try? FileManager.default.removeItem(at: folder) }

    private func model(_ scene: DJIDroneSession.PretendScene) async throws -> DroneImportModel {
      DroneImportModel(
        session: try await DJIDroneSession.pretend(scene, into: folder),
        destination: DroneImportDestination(name: "Aerials", folder: folder, scope: folder),
        hooks: DroneImportHooks(
          onImported: { result, _ in self.landed.append(result) }, onClose: {},
          onOpenFolder: { _ in }, onShow: { _ in },
          onStitch: { _, _ in }))
    }

    private func until(_ what: String, _ condition: () -> Bool) async throws {
      for _ in 0..<2000 {
        if condition() { return }
        try await Task.sleep(for: .milliseconds(5))
      }
      XCTFail("never: \(what)")
      throw CancellationError()
    }

    func testChoosingSaysWhatIsChosenAndWhetherItFits() async throws {
      let model = try await model(.choose)
      XCTAssertEqual(model.title, "Mavic 4 Pro")
      XCTAssertTrue(
        model.meta.hasPrefix("Internal · 8 photos, 1 series, 3 panoramas and 4 videos · "),
        model.meta)
      XCTAssertEqual(model.bar?.canImport, false)
      XCTAssertNil(model.bar?.count)

      let days = DJIDay.days(of: model.shown)
      XCTAssertEqual(days.map { model.choice(in: $0) }, [.select, .select, .allImported])
      model.choose(days[0], isChosen: true)
      XCTAssertEqual(model.choice(in: days[0]), .clear)
      XCTAssertEqual(model.bar?.count, days[0].count.text)
      XCTAssertEqual(model.bar?.canImport, true)
      XCTAssertTrue(model.hasNewToChoose)
      model.chooseAllNew()
      XCTAssertFalse(model.hasNewToChoose)
      XCTAssertEqual(model.tile(for: days[2].items[0]), .imported)
    }

    func testVideosAreApartAndNeverChosenWithThePhotos() async throws {
      let model = try await model(.choose)
      XCTAssertTrue(model.hasBothShelves)
      XCTAssertEqual(model.shelf, .photos)
      XCTAssertFalse(model.shown.contains(where: \.isVideo))
      model.chooseAllNew()
      XCTAssertFalse(model.session.chosen.contains(where: \.isVideo))
      let photos = model.session.chosen.count

      model.open(.videos)
      XCTAssertEqual(model.shown.count, 4)
      XCTAssertTrue(model.shown.allSatisfy(\.isVideo))
      XCTAssertTrue(model.hasNewToChoose)
      model.chooseAllNew()
      XCTAssertEqual(model.session.chosen.count, photos + 3, "one is already in Maple")
      XCTAssertEqual(model.bar?.count, DJICount(model.session.chosen).text)
    }

    func testATileSaysWhatAVideoAndAShootAre() async throws {
      let model = try await model(.choose)
      let video = try XCTUnwrap(model.session.contents.items.first(where: \.isVideo))
      let size = DroneImportModel.size(71_000_000)
      let open = DroneTileState.open(isChosen: false, isUnfinished: false)
      XCTAssertEqual(open.tag(for: video), "VIDEO · 0:55 · \(size)")
      XCTAssertEqual(DroneTileState.imported.tag(for: video), "VIDEO · IN MAPLE")
      XCTAssertEqual(video.spokenName, "Video \(video.name), 55 seconds, \(size)")
      let series = try XCTUnwrap(model.session.contents.items.first(where: \.isSeries))
      XCTAssertEqual(open.tag(for: series), "SERIES · 24")
      let copying = DroneTileState.current(fraction: 0, original: 3, of: 24)
      XCTAssertEqual(copying.tag(for: series), "SERIES · 3 OF 24")
      let photo = try XCTUnwrap(
        model.session.contents.items.first { !$0.isPanorama && !$0.isSeries && !$0.isVideo })
      XCTAssertNil(open.tag(for: photo))
    }

    func testTheShelfOnScreenStaysWhenMoreTurnsUp() async throws {
      let model = try await model(.choose)
      let all = model.session.contents.items
      model.session.contents.items = all.filter(\.isVideo)
      XCTAssertEqual(model.shelf, .videos)
      XCTAssertFalse(model.hasBothShelves)
      model.settleShelf()
      model.session.contents.items = all
      XCTAssertEqual(model.shelf, .videos)
      XCTAssertTrue(model.hasBothShelves)
      model.choose(try XCTUnwrap(DJIDay.days(of: model.shown).first), isChosen: true)
      XCTAssertTrue(model.session.chosen.allSatisfy(\.isVideo))
    }

    func testAShootIsNotCopiedBeforeAllOfItIsKnown() async throws {
      let model = try await model(.choose)
      let lead = DJIImportItem(
        kind: .photo(
          DJIPhoto(
            id: 0x4001_0400, listedBytes: 1000,
            originalPath: "DCIM/DJI_001/DJI_20260309150000_0400_D_001.DNG")), captured: nil)
      model.session.contents.items.append(lead)
      model.session.setChosen([lead], to: true)
      XCTAssertEqual(model.bar?.canImport, true, "nothing more is being read")
      model.session.contents.hasReadEveryFile = false
      model.session.contents.isReadingEveryFile = true
      XCTAssertEqual(model.bar?.canImport, false)
      XCTAssertEqual(model.listReading, "Reading interval and burst photos")
      XCTAssertEqual(model.bar?.size, "Reading the rest of the photos")

      model.session.stopReading()
      XCTAssertEqual(model.bar?.size, "Reading stopped before all photos were listed")
      XCTAssertEqual(model.bar?.canImport, false)

      model.open(.microSD)
      model.session.contents = DJIDroneSession.Contents()
      model.session.contents.items = [
        DJIImportItem(
          kind: .photo(
            DJIPhoto(
              id: 0x0001_0001, listedBytes: 1000,
              originalPath: "DCIM/DJI_001/DJI_20260309150000_0001_D.DNG")), captured: nil)
      ]
      model.session.contents.hasReadEveryFile = true
      XCTAssertEqual(model.bar?.size, "Open Internal to read the rest of its photos")
      XCTAssertEqual(model.bar?.canImport, false)
      XCTAssertNil(model.session.importChosen(into: folder))
    }

    func testAnImportTellsTheHostWhatLandedAndThenShowsOnlyThat() async throws {
      let model = try await model(.picked)
      let chosen = model.session.chosen.count
      model.importChosen()
      try await until("landed") { !landed.isEmpty }
      XCTAssertEqual(model.session.phase, .done)
      XCTAssertEqual(model.shown.count, chosen)
      XCTAssertTrue(model.shown.allSatisfy { model.tile(for: $0) == .finished })
      XCTAssertEqual(landed.count, 1)
      XCTAssertEqual(landed[0].panoramas.count, model.session.result.panoramas.count)
      XCTAssertFalse(model.leave(), "a finished import is not kept")
    }

    func testTheBarCountsOnlyWhatIsStillToCopy() async throws {
      let model = try await model(.stopped)
      model.importMore()
      try await until("browsing") { model.session.phase == .browsing }
      try await until("measured") { model.session.chosenSize.unmeasured == 0 }
      model.measureRoom()
      let left = model.session.chosenSize(besides: model.originalsHere).bytes
      XCTAssertLessThan(left, model.session.chosenSize.bytes)
      let bar = try XCTUnwrap(model.bar)
      XCTAssertTrue(bar.size.hasPrefix(DroneImportModel.size(left)), bar.size)
    }

    func testAnImportThatEndedEarlySaysHowToGoOn() async throws {
      let unreachable = try await model(.unreachable)
      XCTAssertEqual(unreachable.meta, "Maple could not reach the drone")
      XCTAssertTrue(
        unreachable.stoppedDetail.hasPrefix("Switch the drone on"), unreachable.stoppedDetail)
      XCTAssertNotNil(unreachable.leftLine)

      let partly = try await model(.partly)
      XCTAssertEqual(partly.meta, "Import ended early")
      let chosen = partly.session.itemsToCopy.count
      XCTAssertEqual(
        partly.leftLine, "1 of the \(chosen) you chose could not be copied. Carry on tries again.")
      XCTAssertEqual(partly.shown.count { partly.tile(for: $0) == .leftOut }, 1)
      XCTAssertTrue(partly.leave(), "it can still be carried on")
      let done = try await model(.done)
      XCTAssertNil(done.leftLine)
    }

    func testLeavingKeepsACopyThatCanStillGoOn() async throws {
      let copying = try await model(.copying)
      XCTAssertTrue(copying.leave())
      XCTAssertEqual(copying.session.phase, .copying)
      copying.session.close()

      let stopped = try await model(.stopped)
      XCTAssertEqual(stopped.meta, "The drone’s Wi-Fi dropped")
      XCTAssertTrue(stopped.leave())

      let choosing = try await model(.choose)
      XCTAssertFalse(choosing.leave())
      XCTAssertFalse(choosing.session.isOnDroneWiFi)
    }

    func testRowsNameEachDayOnceAndHoldEveryPicture() async throws {
      let model = try await model(.choose)
      for width in [353.0, 760.0] {
        let rows = model.rows(width: width, isPhone: width < 600)
        XCTAssertEqual(rows.compactMap(\.day).count, 3)
        XCTAssertEqual(rows.flatMap(\.tiles).map(\.id), model.shown.map(\.id))
        XCTAssertEqual(Set(rows.map(\.id)).count, rows.count)
        let gap = DroneGridLayout.gap(isPhone: width < 600)
        for row in rows {
          let total =
            row.tiles.map(\.width).reduce(0, +) + gap * CGFloat(max(row.tiles.count - 1, 0))
          XCTAssertLessThanOrEqual(total, width + 0.5)
        }
      }
    }

    private func panoramaRows(_ count: Int, width: CGFloat) -> [DroneGridRow] {
      let items = (1...count).map { number in
        DJIImportItem(
          kind: .panorama(
            DJIPanoramaFolder(
              storage: 1, path: "DCIM/PANORAMA/001_000\(number)/", first: nil, fileDate: nil)),
          captured: Date(timeIntervalSince1970: 1_773_066_150))
      }
      return DroneGridLayout.rows(for: .init(items: items, width: width, isPhone: true))
        .filter { !$0.tiles.isEmpty }
    }

    func testADaysLastPanoramasAreAsWideAsTheOnesOverThem() throws {
      let gap = DroneGridLayout.gap(isPhone: true)
      let gutter = DroneGridLayout.gutter
      for width in stride(from: 330.0, through: 1300, by: 7) {
        let perRow = try XCTUnwrap(panoramaRows(9, width: width).first).tiles.count
        let grid = DroneGridLayout.hasGutter(width: width) ? width - gutter : width
        guard perRow * 2 <= 9 else { continue }
        for rows in [panoramaRows(perRow * 2, width: width), panoramaRows(perRow, width: width)] {
          for row in rows {
            let total = row.tiles.map(\.width).reduce(0, +) + gap * CGFloat(row.tiles.count - 1)
            XCTAssertEqual(total, grid, accuracy: 0.01, "\(rows.count) rows at \(width)")
          }
        }
        let short = panoramaRows(perRow + 1, width: width)
        if perRow > 1, short.count == 2 {
          XCTAssertEqual(short[0].height, short[1].height, accuracy: 0.01)
        }
      }
    }

    func testAListThatCannotBeReadCanBePassedOn() async throws {
      let model = try await model(.unlisted)
      XCTAssertTrue(model.session.contents.photosUnavailable)
      XCTAssertEqual(model.shown.count, 3)
      let problem = try XCTUnwrap(model.session.contents.photoProblem)
      let report = problem.text
      XCTAssertTrue(report.hasPrefix("Maple build "), report)
      XCTAssertTrue(report.hasSuffix(problem.details), report)
    }

    func testAListThatFailsWhileReadingCanBeTriedAgainAtOnce() async throws {
      let model = try await model(.unlistedReading)
      XCTAssertNotNil(model.session.contents.photoProblem)
      model.tryAgain()
      XCTAssertTrue(model.session.isScanning)
      XCTAssertNil(model.session.contents.photoProblem)
    }

    func testPhotosLeadTheScreenWhilePanoramasAreStillRead() async throws {
      let model = try await model(.read)
      XCTAssertTrue(model.session.isScanning)
      XCTAssertFalse(model.shown.isEmpty)
      XCTAssertFalse(model.isReading, "the photos are not kept waiting")
      XCTAssertTrue(model.meta.hasSuffix("reading panoramas"), model.meta)
      XCTAssertNotNil(model.bar)
    }

    func testPanoramasOpenOneAfterAnotherUntilOneIsLeftUnfinished() {
      let sets = (1...3).map { [AssetRef.preview(displayName: "PANO_\($0).DNG")] }
      var queue = PanoMergeQueue(sets)
      queue.finishFirst()
      XCTAssertTrue(queue.closeFirst())
      XCTAssertEqual(queue.current, sets[1])
      XCTAssertFalse(queue.closeFirst())
      XCTAssertNil(queue.current)
      var empty = PanoMergeQueue()
      XCTAssertFalse(empty.closeFirst())
    }

    func testTheDroneStandsOnTheFolderItWasOpenedFrom() async throws {
      let model = try await model(.find)
      let level = FolderLevel(path: "/a/b", title: "b", browseVM: BrowseViewModel())
      let path: [LibraryDestination] = [.folder(level), .drone(model)]
      XCTAssertEqual(LibraryDestination.pushedDestinations(in: path), path)
      XCTAssertEqual(LibraryDestination.folderEntries(in: path), [.folder(level)])
      XCTAssertEqual(
        LibraryDestination.applyingPushedDestinations([.folder(level)], to: path),
        [.folder(level)])
      XCTAssertTrue(LibraryDestination.hasDrone(in: path))
      XCTAssertFalse(LibraryDestination.hasDrone(in: [.folder(level)]))
      model.session.close()
    }
  }

#endif
