// SecondAppPreviewUploads.swift — where the second app puts the editor's
// developed preview of a photo on its own server. The server renders that
// photo's thumbnail again from it; Maple then asks the source for the
// thumbnail anew when the editor is left.

import Foundation
import MapleRender

public actor SecondAppPreviewUploads: DisplayPreviewSink {
  public private(set) var uploads: [Data] = []

  public init() {}

  public func write(_ bytes: Data) async { uploads.append(bytes) }
}
