import Foundation

/// Remote branch decoding reads a session-owned copy of confirmed XMP. It
/// never modifies the original or creates a synthetic sibling on the share.
final class WorkflowRenderSidecar: Sendable {
  let directory = FileManager.default.temporaryDirectory.appendingPathComponent(
    "maple-workflow-\(UUID().uuidString)", isDirectory: true)
  var url: URL { directory.appendingPathComponent("selected.xmp") }
  func write(_ xml: String) throws {
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    try Data(xml.utf8).write(to: url, options: .atomic)
  }
  deinit { try? FileManager.default.removeItem(at: directory) }
}
