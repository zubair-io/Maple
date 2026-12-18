import Foundation
import Testing

@testable import MapleCore
@testable import MapleLibrary

@MainActor
@Suite("Browse query over the shared Rust grammar")
struct BrowseQueryTests {
  private func browse() async -> (BrowseViewModel, [AssetRef]) {
    let vm = BrowseViewModel()
    let assets = ["DSCF4111.RAF", "DSCF4127.RAF", "DJI_0621.DNG", "IMG_10189.HEIC"].map { name in
      AssetRef(
        displayName: name, hintExtension: (name as NSString).pathExtension.lowercased(),
        stableID: name, bytesProvider: { Data() })
    }
    let facts: [String: GridFilterMetadata] = [
      "DSCF4111.RAF": .init(
        culling: CullingState(stars: 3, flag: .pick, colorLabel: .red), hasEdits: false,
        camera: "X-T5"),
      "DSCF4127.RAF": .init(culling: CullingState(stars: 4), hasEdits: true, camera: "X-T5"),
      "DJI_0621.DNG": .init(
        culling: CullingState(flag: .reject), hasEdits: false, camera: "Mavic 3 Pro"),
      "IMG_10189.HEIC": .init(
        culling: CullingState(stars: 5), hasEdits: false, camera: "iPhone 15 Pro"),
    ]
    vm.assets = assets
    vm.setQuery("rating:1")
    await vm.loadGridFilterMetadata { asset in facts[asset.displayName]! }
    return (vm, assets)
  }

  private func names(_ vm: BrowseViewModel) -> [String] {
    vm.gridAssets(sessions: [:]).map(\.displayName)
  }

  @Test("Typed tokens and words filter the folder")
  func typedQuery() async {
    let (vm, _) = await browse()
    #expect(names(vm) == ["DSCF4111.RAF", "DSCF4127.RAF", "IMG_10189.HEIC"])
    vm.setQuery("rating:3 kind:raw")
    #expect(names(vm) == ["DSCF4111.RAF", "DSCF4127.RAF"])
    vm.setQuery("color:red")
    #expect(names(vm) == ["DSCF4111.RAF"])
    vm.setQuery("camera:\"mavic 3 pro\"")
    #expect(names(vm) == ["DJI_0621.DNG"])
    vm.setQuery("edited:yes")
    #expect(names(vm) == ["DSCF4127.RAF"])
    vm.setQuery("camera:z8")
    #expect(names(vm).isEmpty)
  }

  @Test("A chip writes its token and keeps the rest of the query")
  func chipWritesToken() async {
    let (vm, _) = await browse()
    vm.setQuery("dscf rating:3")
    vm.setQueryFacet(.flag, to: "pick")
    #expect(vm.query == "dscf rating:3 flag:pick")
    vm.setQueryFacet(.camera, to: "Mavic 3 Pro")
    #expect(vm.query == "dscf rating:3 flag:pick camera:\"Mavic 3 Pro\"")
    vm.setQueryFacet(.rating, to: nil)
    #expect(vm.query == "dscf flag:pick camera:\"Mavic 3 Pro\"")
    #expect(vm.gridFilter == nil)
    vm.setQueryFacet(.camera, to: nil)
    vm.setQuery("flag:pick")
    #expect(vm.gridFilter == .picks)
  }

  @Test("Menus count each value against the rest of the query")
  func facetCounts() async {
    let (vm, _) = await browse()
    vm.setQuery("flag:pick")
    let outcome = vm.queryOutcome(sessions: [:], withCounts: true)
    #expect(outcome.value(of: .flag) == "pick")
    #expect(outcome.counts(of: .rating).map(\.count) == [1, 0, 1, 1, 0, 0])
    #expect(outcome.counts(of: .flag).first == .init(value: "any", count: 4))
    #expect(outcome.counts(of: .camera).map(\.value) == ["any", "X-T5"])
  }

  @Test("An empty query counts without hiding anything")
  func emptyQueryCounts() async {
    let (vm, assets) = await browse()
    vm.setQuery("")
    #expect(vm.gridAssets(sessions: [:]).map(\.id) == assets.map(\.id))
    let counts = vm.queryOutcome(sessions: [:], withCounts: true).counts(of: .kind)
    #expect(counts.map(\.count) == [4, 3, 0, 1, 0])
  }

  @Test("A new query after a failed read asks for the facts again")
  func queryAfterFailedReadReloads() async {
    struct Unreadable: Error {}
    let (vm, _) = await browse()
    await vm.loadGridFilterMetadata { _ in throw Unreadable() }
    let request = vm.gridFilterLoadRequest
    vm.setQuery("flag:pick")
    #expect(vm.gridFilterLoading)
    #expect(vm.gridFilterError == nil)
    #expect(vm.gridFilterLoadRequest != request)
  }
}
