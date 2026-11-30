import Foundation

extension SidecarOwnership {
  /// The non-directory names directly inside `primaryPath`'s folder. The SMB
  /// transport reports no per-share case sensitivity, so callers fold case here
  /// — the over-inclusive side, matching SMB's usual semantics.
  static func smbSiblingNames(of primaryPath: String, transport: SMBFileTransport) async throws
    -> [String]
  {
    try await smbFileNames(
      inDirectory: (primaryPath as NSString).deletingLastPathComponent, transport: transport)
  }

  static func smbFileNames(inDirectory dir: String, transport: SMBFileTransport) async throws
    -> [String]
  {
    let prefix = dir.hasSuffix("/") ? dir : dir + "/"
    return try await transport.contentsOfDirectory(atPath: dir, recursive: false)
      .compactMap { attrs -> String? in
        guard (attrs[.isDirectoryKey] as? Bool) != true, let name = attrs[.nameKey] as? String
        else { return nil }
        let path = (attrs[.pathKey] as? String) ?? prefix + name
        let relative = path.hasPrefix(prefix) ? String(path.dropFirst(prefix.count)) : name
        return relative.contains("/") ? nil : name
      }
  }

  static func smbStemClaimedBySibling(
    _ primaryPath: String, excluding: [String] = [], transport: SMBFileTransport
  ) async -> Bool {
    guard let names = try? await smbSiblingNames(of: primaryPath, transport: transport)
    else { return true }
    return stemClaimedBySibling(primaryPath: primaryPath, siblingNames: names, excluding: excluding)
  }

  /// Only a matching, nonzero server file id proves that two spellings name
  /// one file. Unknown identity must retain normal collision handling, since
  /// a case-sensitive share can hold unrelated edits at both spellings.
  static func sameSMBFile(_ a: String, _ b: String, transport: SMBFileTransport) async -> Bool {
    guard exact(a) != exact(b) else { return true }
    guard folded(a) == folded(b),
      let ia = try? await transport.attributesOfItem(atPath: a),
      let ib = try? await transport.attributesOfItem(atPath: b)
    else { return false }
    let idA = (ia[.documentIdentifierKey] as? NSNumber)?.uint64Value ?? 0
    let idB = (ib[.documentIdentifierKey] as? NSNumber)?.uint64Value ?? 0
    return idA != 0 && idB != 0 && idA == idB
  }

  static func smbSidecarAlreadyCarried(
    _ source: String, at destination: String, transport: SMBFileTransport
  ) async -> Bool {
    guard let a = try? await transport.readFile(atPath: source),
      let b = try? await transport.readFile(atPath: destination)
    else { return false }
    return a == b
  }
}
