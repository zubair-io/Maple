import Foundation

/// Why the last imports ended early, one line for each, kept where a computer
/// the phone trusts can read it. It names no device, network or picture.
enum DJIImportRecord {
  private static let mostLines = 20

  /// Returns all that is kept.
  static func note(_ line: String, in folder: URL) -> String {
    let url = folder.appending(path: "last-imports.txt")
    let build = Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "?"
    let earlier = (try? String(contentsOf: url, encoding: .utf8))?.split(separator: "\n") ?? []
    let lines = earlier.suffix(mostLines - 1).map(String.init) + ["Build \(build): \(line)"]
    let text = lines.joined(separator: "\n")
    do {
      try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
      try Data(text.utf8).write(to: url, options: .atomic)
    } catch { djiLog.error("The import record was not kept: \(error.localizedDescription)") }
    return text
  }
}
