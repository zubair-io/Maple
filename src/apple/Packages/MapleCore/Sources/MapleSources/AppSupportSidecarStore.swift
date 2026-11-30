// AppSupportSidecarStore.swift
//
// File-per-PHAsset `.xmp` sidecar store holding the canonical Maple edits
// for PhotoKit-backed photos (`PhotoKitSidecarStore` reads and writes it).
// Same on-disk format as `XMPSidecarStore`, keyed by `phassetLocalId`
// instead of by raw file URL. Atomic writes via temp + `replaceItemAt`.

import Foundation

// MARK: - AppSupportSidecarStoreError

/// Errors thrown by `AppSupportSidecarStore.read(phassetLocalId:)`.
public enum AppSupportSidecarStoreError: Error, LocalizedError, Sendable {
  /// The sidecar file exists but its bytes are not valid UTF-8.
  case decodeFailed(URL)

  public var errorDescription: String? {
    switch self {
    case .decodeFailed(let url):
      return "PhotoKit sidecar at \(url.lastPathComponent) is not valid UTF-8"
    }
  }
}

// MARK: -

public final class AppSupportSidecarStore {

  static let appGroupID = "group.app.justmaple.aperture"
  private static let directoryName = "PhotoKitSidecars"

  /// `Maple/PhotoKitSidecars/` inside the App Group container, where existing
  /// installs already keep their PhotoKit edits (#4717). A process without
  /// the App Group entitlement (the SwiftPM test runner, a stray dev build)
  /// is handed a container it cannot write under and falls back to
  /// `~/Library/Application Support/Maple`. Creates the directory if missing.
  public static func defaultRoot() throws -> URL {
    let fm = FileManager.default
    let legacy = try fm.url(
      for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true
    ).appendingPathComponent("Maple", isDirectory: true)
    let shared = fm.containerURL(forSecurityApplicationGroupIdentifier: appGroupID)?
      .appendingPathComponent("Maple", isDirectory: true)
    guard let shared, (try? fm.createDirectory(at: shared, withIntermediateDirectories: true)) != nil
    else { return try defaultRoot(in: legacy) }
    try moveLegacyDirectory(from: legacy, to: shared)
    return try defaultRoot(in: shared)
  }

  public static func defaultRoot(in root: URL) throws -> URL {
    let dir = root.appendingPathComponent(directoryName, isDirectory: true)
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    return dir
  }

  /// Moves (never copies) a pre-#4717 per-process sidecar directory, and only
  /// when the shared root has none yet, so nothing reappearing at the old path
  /// can clobber newer edits.
  private static func moveLegacyDirectory(from legacy: URL, to shared: URL) throws {
    let fm = FileManager.default
    let source = legacy.appendingPathComponent(directoryName, isDirectory: true)
    let destination = shared.appendingPathComponent(directoryName, isDirectory: true)
    guard legacy.standardizedFileURL != shared.standardizedFileURL,
      fm.fileExists(atPath: source.path), !fm.fileExists(atPath: destination.path)
    else { return }
    try fm.moveItem(at: source, to: destination)
  }

  private let root: URL

  public init(root: URL) {
    self.root = root
  }

  /// PHAsset `localIdentifier` strings look like
  /// "BFBBE32B-2C39-43A5-B7FC-1E9BC0577CFE/L0/001" — slashes would create
  /// unintended subdirectories, so `/` becomes `_`. The raw identifier is
  /// also stored inside the XMP payload (`maple:phassetLocalId`), which is
  /// the canonical round-trip source. Callers share this path rather than
  /// reproduce the encoding (#4047).
  public func sidecarURL(phassetLocalId: String) -> URL {
    root.appendingPathComponent(phassetLocalId.replacingOccurrences(of: "/", with: "_") + ".xmp")
  }

  /// Read the sidecar for `phassetLocalId`.
  ///
  /// Returns `nil` when no sidecar file exists for this identifier.
  /// Throws `AppSupportSidecarStoreError.decodeFailed` when the file exists
  /// but its bytes cannot be decoded as UTF-8 — callers should treat this
  /// as a corruption signal rather than silently falling back to defaults,
  /// which would discard the user's edits.
  public func read(phassetLocalId: String) throws -> String? {
    let u = sidecarURL(phassetLocalId: phassetLocalId)
    guard FileManager.default.fileExists(atPath: u.path) else { return nil }
    let data = try Data(contentsOf: u)
    guard let s = String(data: data, encoding: .utf8) else {
      throw AppSupportSidecarStoreError.decodeFailed(u)
    }
    return s
  }

  /// Atomic write: temp file → `replaceItemAt`. Overwrites any existing
  /// row at the same key. Leaves no orphan `.tmp` files on success.
  public func write(phassetLocalId: String, xmp: String) throws {
    let final = sidecarURL(phassetLocalId: phassetLocalId)
    let tmp = final.deletingLastPathComponent()
      .appendingPathComponent(".\(final.lastPathComponent).tmp")
    try Data(xmp.utf8).write(to: tmp, options: .atomic)
    do {
      _ = try FileManager.default.replaceItemAt(final, withItemAt: tmp)
    } catch {
      try? FileManager.default.removeItem(at: tmp)
      throw error
    }
  }

  /// Idempotent — a delete on a missing key is a no-op.
  public func delete(phassetLocalId: String) throws {
    let u = sidecarURL(phassetLocalId: phassetLocalId)
    if FileManager.default.fileExists(atPath: u.path) {
      try FileManager.default.removeItem(at: u)
    }
  }
}
