import Foundation

// Apple CI stages Packages and test-fixtures together outside the checkout.
func rawDerivativeFixture(_ relativePath: String) -> URL? {
  var directory = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
  while directory.path != "/" {
    let candidate = directory.appendingPathComponent(relativePath)
    if FileManager.default.fileExists(atPath: candidate.path) { return candidate }
    directory.deleteLastPathComponent()
  }
  return nil
}
