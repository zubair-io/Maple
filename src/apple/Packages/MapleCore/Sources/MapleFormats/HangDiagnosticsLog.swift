// HangDiagnosticsLog.swift — the system's own hang reports (#6467).
//
// MetricKit delivers a diagnostic payload for every hang it caught, with the
// main thread's call stacks, at most once a day and for released builds too.
// Each hang is logged under the "stall" category and its call-stack tree is
// kept as JSON under Caches/app.justmaple.aperture/hangs/ (the newest 20), so
// a freeze the watchdog could only time can be read back with its stacks.

#if os(iOS) || os(macOS)
  import Foundation
  import MetricKit
  import os

  public final class HangDiagnosticsLog: NSObject, MXMetricManagerSubscriber, @unchecked Sendable {
    public static let shared = HangDiagnosticsLog()

    static let keptReports = 20

    private let logger = Logger(subsystem: "app.justmaple.aperture", category: "stall")
    private let directory: URL? = FileManager.default
      .urls(for: .cachesDirectory, in: .userDomainMask).first?
      .appendingPathComponent("app.justmaple.aperture", isDirectory: true)
      .appendingPathComponent("hangs", isDirectory: true)

    public func start() {
      MXMetricManager.shared.add(self)
    }

    public func didReceive(_ payloads: [MXDiagnosticPayload]) {
      let hangs = payloads.flatMap { $0.hangDiagnostics ?? [] }
      for hang in hangs {
        let seconds = hang.hangDuration.converted(to: .seconds).value
        logger.error("hang \(seconds, format: .fixed(precision: 2), privacy: .public) s")
        keep(hang.callStackTree.jsonRepresentation())
      }
    }

    private func keep(_ report: Data) {
      guard let directory else { return }
      let fm = FileManager.default
      try? fm.createDirectory(at: directory, withIntermediateDirectories: true)
      let name = "hang-\(Int(Date().timeIntervalSince1970 * 1000)).json"
      try? report.write(to: directory.appendingPathComponent(name), options: .atomic)
      let reports =
        (try? fm.contentsOfDirectory(at: directory, includingPropertiesForKeys: nil)) ?? []
      let oldestFirst = reports.sorted { $0.lastPathComponent < $1.lastPathComponent }
      for stale in oldestFirst.dropLast(Self.keptReports) { try? fm.removeItem(at: stale) }
    }
  }
#endif
