import MapleLibrary
import SwiftUI

private struct BatchAdjustmentLibraryKey: EnvironmentKey {
  static let defaultValue: BatchAdjustmentLibrary? = nil
}

extension EnvironmentValues {
  /// The library a batch adjustment writes to, frozen by the shell.
  public var batchAdjustmentLibrary: BatchAdjustmentLibrary? {
    get { self[BatchAdjustmentLibraryKey.self] }
    set { self[BatchAdjustmentLibraryKey.self] = newValue }
  }
}
