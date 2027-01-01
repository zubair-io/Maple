import Foundation
import Testing

@testable import MapleCore
@testable import MapleLibrary

@MainActor
@Suite("Browse arrangement: sort, group and fold")
struct BrowseArrangementTests {
  private func day(_ text: String, hour: Int) -> Date {
    let parts = text.split(separator: "-").compactMap { Int($0) }
    let utc = TimeZone(identifier: "UTC")!
    return Calendar(identifier: .gregorian).date(
      from: DateComponents(
        timeZone: utc, year: parts[0], month: parts[1], day: parts[2], hour: hour))!
  }

  private func browse() -> BrowseViewModel {
    let vm = BrowseViewModel()
    vm.arrangements = [:]
    let photos: [(String, Date?)] = [
      ("IMG_10.JPG", day("2026-03-08", hour: 9)),
      ("IMG_9.JPG", day("2026-03-07", hour: 18)),
      ("DJI_1.DNG", day("2026-03-07", hour: 10)),
      ("scan.tif", nil),
    ]
    vm.assets = photos.map { name, date in
      AssetRef(
        url: URL(fileURLWithPath: "/library/Lisbon/\(name)"), scopeParentURL: nil,
        captureDate: date)
    }
    return vm
  }

  private func names(_ sections: [BrowseSection]) -> [[String]] {
    sections.map { $0.assets.map(\.displayName) }
  }

  @Test("Photos fold by day in capture order, undated last")
  func groupsByDay() {
    let vm = browse()
    let sections = vm.arrangedSections(vm.assets, sessions: [:])
    #expect(names(sections) == [["DJI_1", "IMG_9"], ["IMG_10"], ["scan"]])
    #expect(sections.map(\.detail) == ["2 photos", "1 photo", "1 photo"])
    #expect(sections.last?.title == "No capture date")
    #expect(sections.map { $0.day?.day } == ["sat 7", "sun 8", "No date"])
    #expect(sections.map(\.gutterDetail) == ["March · 2", "March · 1", "1"])
    #expect(sections.first?.title.contains("7") == true)
  }

  @Test("A pinch steps through the sizes More lists and stops at the ends")
  func sizeSteps() {
    typealias Size = BrowseArrangement.TileSize
    #expect(Size.phone == .small)
    #expect(Size.allCases.map { $0.stepped(larger: true) } == [.medium, .large, .large])
    #expect(Size.allCases.map { $0.stepped(larger: false) } == [.small, .small, .medium])
  }

  @Test("Picking the current sort again turns it around")
  func sortTurnsAround() {
    let vm = browse()
    vm.setArrangement(vm.arrangement.sorting(by: .captured))
    #expect(!vm.arrangement.ascending)
    #expect(
      names(vm.arrangedSections(vm.assets, sessions: [:]))
        == [["IMG_10"], ["IMG_9", "DJI_1"], ["scan"]])
    vm.setArrangement(vm.arrangement.sorting(by: .name).grouping(by: .nothing))
    #expect(vm.arrangement.ascending)
    #expect(
      names(vm.arrangedSections(vm.assets, sessions: [:]))
        == [["DJI_1", "IMG_9", "IMG_10", "scan"]])
  }

  @Test("Each folder keeps its own arrangement, and folds reset with the folder")
  func keptPerFolder() {
    let vm = browse()
    vm.currentFolderURL = URL(fileURLWithPath: "/library/Lisbon")
    vm.setArrangement(vm.arrangement.sized(.large))
    vm.toggleSection("2026-03-07")
    #expect(vm.foldedSections == ["2026-03-07"])
    vm.currentFolderURL = URL(fileURLWithPath: "/library/Porto")
    #expect(vm.arrangement == .standard)
    #expect(vm.foldedSections.isEmpty)
    vm.currentFolderURL = URL(fileURLWithPath: "/library/Lisbon")
    #expect(vm.arrangement.size == .large)
  }

  @Test("Wide screens start with large photos, narrower ones with medium")
  func startingSize() {
    typealias Size = BrowseArrangement.TileSize
    #expect(Size.standard(width: 1292) == .large)
    #expect(Size.standard(width: 1063) == .large)
    #expect(Size.standard(width: 1032) == .medium)
    #expect(Size.standard(width: 886) == .medium)
    #expect(Size.standard(width: 0) == .medium)
  }

  @Test("A stored size is kept as it was; other choices store no size")
  func storedSizeIsKept() throws {
    let before = Data(
      #"{"/a":{"sort":"name","ascending":true,"grouping":"day","size":"medium"}}"#.utf8)
    let read = try JSONDecoder().decode([String: BrowseArrangement].self, from: before)
    #expect(read["/a"]?.size == .medium)

    let sorted = BrowseArrangement.standard.sorting(by: .name).grouping(by: .nothing)
    #expect(sorted.size == nil)
    let kept = try JSONDecoder().decode(
      BrowseArrangement.self, from: JSONEncoder().encode(sorted))
    #expect(kept == sorted)
    #expect(kept.sized(.small).sorting(by: .size).size == .small)
  }

  @Test("Folded days drop out of keyboard order but stay in the filmstrip")
  func foldedPhotosLeaveTheKeyboardOrder() {
    let vm = browse()
    vm.toggleSection("2026-03-07")
    #expect(vm.arrangedOrder(vm.assets, sessions: [:]).map(\.displayName) == ["IMG_10", "scan"])
    #expect(
      vm.arrangedOrder(vm.assets, sessions: [:], includingFolded: true).map(\.displayName)
        == ["DJI_1", "IMG_9", "IMG_10", "scan"])
  }

  @Test("Day headers count picks once every photo's flag is known")
  func countsPicks() {
    let vm = browse()
    #expect(vm.arrangedSections(vm.assets, sessions: [:]).first?.detail == "2 photos")
    vm.gridFilterMetadata = Dictionary(
      uniqueKeysWithValues: vm.assets.map { asset in
        let pick = asset.displayName == "IMG_9"
        return (
          asset.id,
          GridFilterMetadata(
            culling: CullingState(stars: 3, flag: pick ? .pick : .none), hasEdits: false)
        )
      })
    let first = vm.arrangedSections(vm.assets, sessions: [:]).first
    #expect(first?.detail == "2 photos · 1 pick")
    #expect(first?.gutterDetail == "March · 2 · 1 pick")
  }

  @Test("Camera groups and rating sorts ask for sidecar facts; day groups ask for dates")
  func asksForWhatItNeeds() {
    let vm = browse()
    #expect(!vm.arrangementNeedsFacts)
    vm.setArrangement(vm.arrangement.grouping(by: .camera).sorting(by: .name))
    #expect(vm.arrangementNeedsFacts)
  }

  @Test("A grid still asking with the list from before a rename leaves the new order alone")
  func staleListDoesNotStandInForTheNewOne() {
    let vm = browse()
    let before = vm.assets
    vm.assets[2] = AssetRef(
      url: URL(fileURLWithPath: "/library/Lisbon/zebra.DNG"), scopeParentURL: nil,
      captureDate: before[2].captureDate)
    vm.invalidateGridFilterForAssetIdentityChange()
    _ = vm.arrangedOrder(before, sessions: [:])
    let order = vm.arrangedOrder(vm.assets, sessions: [:]).map(\.id)
    #expect(Set(order) == Set(vm.assets.map(\.id)))
  }
}
