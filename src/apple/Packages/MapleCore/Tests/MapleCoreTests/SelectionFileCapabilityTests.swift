import XCTest

@testable import MapleCore
@testable import MapleLibrary

final class SelectionFileCapabilityTests: XCTestCase {
  private actor ReadOnlySource: ImageSource {
    func images() async throws -> [ImageRef] { [] }
    func thumb(for ref: ImageRef) async throws -> Data? { nil }
    func preview(for ref: ImageRef) async throws -> Data? { nil }
    func rawBytes(for ref: ImageRef) async throws -> Data { throw CancellationError() }
    func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {}
  }

  private actor RenamingSource: ImageSource, SourceFileOperations {
    func previewRename(_ batch: SourceRenameBatch) async -> [BatchRenamePreviewItem] { [] }
    func rename(_ batch: SourceRenameBatch) async -> [BatchRenameApplyResult] { [] }
    func images() async throws -> [ImageRef] { [] }
    func thumb(for ref: ImageRef) async throws -> Data? { nil }
    func preview(for ref: ImageRef) async throws -> Data? { nil }
    func rawBytes(for ref: ImageRef) async throws -> Data { throw CancellationError() }
    func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {}
  }

  private let local = AssetRef(url: URL(fileURLWithPath: "/Photos/a.dng"))

  private func sourced(_ provenance: AssetRef.ThumbnailProvenance?) -> AssetRef {
    AssetRef(
      displayName: "b.dng", hintExtension: "dng", stableID: "b",
      thumbnailProvenance: provenance, bytesProvider: { Data() })
  }

  private func can(_ assets: [AssetRef], _ source: (any ImageSource)?) -> Bool {
    SelectionFileCapability.canRenameOrMove(assets, from: source)
  }

  func testTheBuiltInSourcesAreAsTheyWere() {
    XCTAssertFalse(can([], nil))
    XCTAssertTrue(can([local], nil))
    XCTAssertTrue(can([local, local], FilesystemSource()))
    XCTAssertTrue(can([sourced(.smb)], SMBSource()))
    XCTAssertFalse(can([sourced(nil)], SMBSource()), "an SMB photo is one the share listed")
    XCTAssertFalse(can([sourced(.photoKit)], nil))
    XCTAssertFalse(can([local, sourced(.photoKit)], nil))
    XCTAssertFalse(can([local, sourced(.smb)], SMBSource()), "a mixed selection never can")
    XCTAssertFalse(can([sourced(.smb)], nil), "a share that is not connected cannot")
  }

  func testAnotherSourceCanOnlyWhenItCarriesOutFileOperationsItself() {
    let remote = sourced(.remote(origin: "host.test"))
    XCTAssertTrue(can([remote], RenamingSource()))
    XCTAssertFalse(can([remote], ReadOnlySource()))
    XCTAssertFalse(can([remote], nil))
    XCTAssertFalse(can([local, remote], RenamingSource()), "a mixed selection never can")
  }
}
