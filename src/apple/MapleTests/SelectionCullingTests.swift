import MapleCore
import XCTest

@testable import MapleLibraryUI

/// Rating the checked photos (#6806).
@MainActor
final class SelectionCullingTests: XCTestCase {
  private var folder = URL(fileURLWithPath: "/")

  override func setUp() async throws {
    folder = FileManager.default.temporaryDirectory
      .appendingPathComponent("culling-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
  }

  override func tearDown() async throws {
    try? setPermissions(0o755)
    try? FileManager.default.removeItem(at: folder)
  }

  func testARatingIsOnDiskWhenItReturnsAndKeepsTheFlag() async throws {
    let photos = try ["a.jpg", "b.jpg"].map(photo)
    try await XMPSidecarStore(rawURL: photos[0]).writeConfirmed(
      model: .default, culling: CullingState(stars: 0, flag: .pick))
    let failed = await rate(photos)
    XCTAssertEqual(failed, 0)
    for photo in photos {
      let saved = try await XMPSidecarStore(rawURL: photo).loadIfPresent()?.1
      XCTAssertEqual(saved?.stars, 4)
    }
    let first = try await XMPSidecarStore(rawURL: photos[0]).loadIfPresent()?.1
    XCTAssertEqual(first?.flag, .pick)
  }

  func testAReadOnlyFolderIsReported() async throws {
    let photos = try ["a.jpg", "b.jpg"].map(photo)
    try setPermissions(0o555)
    let failed = await rate(photos)
    XCTAssertEqual(failed, 2)
  }

  func testAPhotoWithNoSessionIsReported() async throws {
    let failed = await SelectionCulling.apply(
      { $0.stars = 4 }, to: [AssetRef(url: try photo("a.jpg"))], session: { _ in nil }, prime: nil)
    XCTAssertEqual(failed, 1)
  }

  func testTheCountTakesInFoldedDaysAndSelectAllDoesNot() throws {
    let assets = try ["a.jpg", "b.jpg", "c.jpg"].map { AssetRef(url: try photo($0)) }
    let vm = BrowseViewModel()
    vm.assets = assets
    vm.enterSelectMode()
    vm.toggleSelected(assets[0].id)
    let onScreen = Array(assets.dropFirst())
    let folded = SelectionActions(vm: vm, shown: onScreen, all: assets, dimsUnsupported: false)
    XCTAssertEqual(folded.countLabel, "1 selected")
    try XCTUnwrap(folded.rows.first).action()
    XCTAssertEqual(vm.selectedIDs, Set(assets.map(\.id)))
  }

  private func photo(_ name: String) throws -> URL {
    let url = folder.appendingPathComponent(name)
    try Data([0xFF, 0xD8]).write(to: url)
    return url
  }

  private func setPermissions(_ mode: Int) throws {
    try FileManager.default.setAttributes([.posixPermissions: mode], ofItemAtPath: folder.path)
  }

  /// The sessions belong to nobody else once made, as after leaving a folder.
  private func rate(_ photos: [URL]) async -> Int {
    var primed: [AssetRef.ID: EditSession] = [:]
    return await SelectionCulling.apply(
      { $0.stars = 4 }, to: photos.map { AssetRef(url: $0) },
      session: { primed.removeValue(forKey: $0) },
      prime: { primed[$0.id] = EditSession(asset: $0) })
  }
}
