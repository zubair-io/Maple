import Foundation
import XCTest

@testable import MapleCore
@testable import MapleEditModel
@testable import MapleFormats
@testable import MapleRender

extension NativeExportSnapshotTests {
  func testFilmSimulationsCaptureAndExportWithoutBundledLUTs() async throws {
    let root = try SidecarContractIO.makeTempDirectory(prefix: "native-simulation")
    defer { try? FileManager.default.removeItem(at: root) }
    let repo = (0..<7).reduce(URL(fileURLWithPath: #filePath)) { url, _ in
      url.deletingLastPathComponent()
    }
    let fixture = repo.appendingPathComponent("test-fixtures/batch-transfer/source.dng")
    let workspace = root.appendingPathComponent("queue")
    var sessions: [EditSession] = []
    for id in FilmCatalog.simulationIDs {
      let raw = root.appendingPathComponent(id + ".dng")
      try FileManager.default.copyItem(at: fixture, to: raw)
      let session = EditSession(asset: AssetRef(url: raw))
      await session.loadSidecar()
      session.model.filmLook = id
      session.model.filmGrain = 1.8
      sessions.append(session)
    }
    let record = try await NativeExportCapture.record(
      sessions: sessions, recipe: ExportRecipe(destination: "directory", directory: root.path, overwritePolicy: "error"),
      destination: root, workspace: workspace)
    XCTAssertNil(record.filmDirectory)
    XCTAssertTrue(record.filmHashes.isEmpty)
    for (item, id) in zip(record.items, FilmCatalog.simulationIDs) {
      let model = try XMPParser.parse(data: Data(item.target.xmp.utf8)).0
      XCTAssertEqual(model.filmLook, id)
      XCTAssertEqual(model.filmGrain, 1.8)
    }
    let queue = NativeExportQueue(directory: workspace)
    try await queue.enqueue(record)
    try await queue.run()
    let completed = try await queue.load()
    XCTAssertEqual(completed?.successes, 10, completed?.items.first?.reason ?? "")
  }
}
