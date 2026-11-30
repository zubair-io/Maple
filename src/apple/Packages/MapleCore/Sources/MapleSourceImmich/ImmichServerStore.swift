import Foundation
import Security

/// A connected Immich server. `id` is the normalized base URL (no `/api`).
public struct ImmichServer: Codable, Hashable, Sendable, Identifiable {
  public let id: URL
  public let name: String

  public init(id: URL, name: String) {
    self.id = id
    self.name = name
  }
}

/// Saved Immich servers (UserDefaults) and their API keys (Keychain, never logged).
/// Static and synchronous so a sidecar store can be resolved from a view without awaiting.
public enum ImmichServerStore {
  static let keychainService = "app.justmaple.aperture.immich"
  private static let serversKey = "app.justmaple.aperture.immich.servers"
  public static let changedNotification = Notification.Name("app.justmaple.aperture.immich.serversChanged")

  public static func servers() -> [ImmichServer] {
    guard let data = UserDefaults.standard.data(forKey: serversKey) else { return [] }
    return (try? JSONDecoder().decode([ImmichServer].self, from: data)) ?? []
  }

  public static func server(for id: URL) -> ImmichServer? {
    servers().first { $0.id == id }
  }

  public static func save(_ server: ImmichServer, apiKey: String) throws {
    try writeKey(apiKey, account: server.id.absoluteString)
    let others = servers().filter { $0.id != server.id }
    writeServers(others + [server])
  }

  public static func remove(_ id: URL) {
    writeServers(servers().filter { $0.id != id })
    SecItemDelete(keyQuery(account: id.absoluteString) as CFDictionary)
  }

  public static func client(for id: URL) -> ImmichClient? {
    apiKey(account: id.absoluteString).map { ImmichClient(baseURL: id, apiKey: $0) }
  }

  /// Checks the address and key against the server before anything is saved.
  public static func connect(address: String, apiKey: String) async throws -> ImmichServer {
    let baseURL = try ImmichClient.normalizedBaseURL(address)
    let key = apiKey.trimmingCharacters(in: .whitespacesAndNewlines)
    _ = try await ImmichClient(baseURL: baseURL, apiKey: key).validate()
    let server = ImmichServer(id: baseURL, name: baseURL.host ?? baseURL.absoluteString)
    try save(server, apiKey: key)
    return server
  }

  private static func writeServers(_ servers: [ImmichServer]) {
    guard let data = try? JSONEncoder().encode(servers) else { return }
    UserDefaults.standard.set(data, forKey: serversKey)
    NotificationCenter.default.post(name: changedNotification, object: nil)
  }

  private static func keyQuery(account: String) -> [String: Any] {
    [
      kSecClass as String: kSecClassGenericPassword,
      kSecAttrService as String: keychainService,
      kSecAttrAccount as String: account,
    ]
  }

  private static func writeKey(_ key: String, account: String) throws {
    let query = keyQuery(account: account)
    SecItemDelete(query as CFDictionary)
    let attributes = query.merging([
      kSecValueData as String: Data(key.utf8),
      kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlock,
    ]) { _, new in new }
    let status = SecItemAdd(attributes as CFDictionary, nil)
    guard status == errSecSuccess else { throw ImmichKeychainError(status: status) }
  }

  private static func apiKey(account: String) -> String? {
    let query = keyQuery(account: account).merging([
      kSecReturnData as String: true,
      kSecMatchLimit as String: kSecMatchLimitOne,
    ]) { _, new in new }
    var result: AnyObject?
    guard SecItemCopyMatching(query as CFDictionary, &result) == errSecSuccess,
      let data = result as? Data
    else { return nil }
    return String(data: data, encoding: .utf8)
  }
}

public struct ImmichKeychainError: Error, LocalizedError, Equatable {
  public let status: OSStatus

  public var errorDescription: String? { "The API key could not be saved (Keychain error \(status))." }
}
