// Prints the window number of the largest on-screen window a process owns,
// for `screencapture -l`, which captures a window even behind other windows.
//
//   swift window-id.swift <pid>
import CoreGraphics
import Foundation

guard CommandLine.arguments.count > 1, let pid = Int32(CommandLine.arguments[1]) else {
  FileHandle.standardError.write("usage: window-id.swift <pid>\n".data(using: .utf8)!)
  exit(2)
}
let windows =
  CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
let owned = windows.filter {
  ($0[kCGWindowOwnerPID as String] as? Int32) == pid
    && ($0[kCGWindowLayer as String] as? Int) == 0
}
func area(_ w: [String: Any]) -> Double {
  let b = w[kCGWindowBounds as String] as? [String: Double] ?? [:]
  return (b["Width"] ?? 0) * (b["Height"] ?? 0)
}
guard let best = owned.max(by: { area($0) < area($1) }),
  let number = best[kCGWindowNumber as String] as? Int
else { exit(1) }
print(number)
