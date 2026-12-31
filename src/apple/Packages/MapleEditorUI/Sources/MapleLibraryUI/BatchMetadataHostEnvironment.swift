import MapleLibrary
import SwiftUI

extension EnvironmentValues {
  /// Reads and writes metadata for the photos only the host app can reach.
  @Entry public var batchMetadataHost: BatchMetadataHost? = nil
}
