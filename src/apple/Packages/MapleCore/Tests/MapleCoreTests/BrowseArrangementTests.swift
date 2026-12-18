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
    #expect(sections.first?.title.contains("7") == true)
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
}
