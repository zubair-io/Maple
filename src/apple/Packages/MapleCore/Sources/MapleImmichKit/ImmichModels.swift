import Foundation

public struct ImmichServerVersion: Decodable, Sendable, Equatable, Comparable {
  public let major: Int
  public let minor: Int
  public let patch: Int

  public init(major: Int, minor: Int, patch: Int) {
    self.major = major
    self.minor = minor
    self.patch = patch
  }

  public static let minimumSupported = ImmichServerVersion(major: 3, minor: 0, patch: 0)

  public var isSupported: Bool { self >= Self.minimumSupported }

  public var description: String { "\(major).\(minor).\(patch)" }

  public static func < (lhs: Self, rhs: Self) -> Bool {
    (lhs.major, lhs.minor, lhs.patch) < (rhs.major, rhs.minor, rhs.patch)
  }
}

public struct ImmichAPIKey: Decodable, Sendable, Equatable {
  public let id: String
  public let name: String
  public let permissions: [String]

  public func grants(_ permission: String) -> Bool {
    permissions.contains("all") || permissions.contains(permission)
  }

  public func missing(_ required: [String]) -> [String] {
    required.filter { !grants($0) }
  }
}

public struct ImmichAlbum: Decodable, Sendable, Equatable, Identifiable {
  public let id: String
  public let albumName: String
  public let assetCount: Int
  public let albumThumbnailAssetId: String?
}

public struct ImmichExif: Decodable, Sendable, Equatable {
  public let rating: Int?
  public let dateTimeOriginal: String?
  public let fileSizeInByte: Int64?
}

public struct ImmichAssetStack: Decodable, Sendable, Equatable {
  public let id: String
  public let primaryAssetId: String
}

public struct ImmichAsset: Decodable, Sendable, Equatable, Identifiable {
  public enum Kind: String, Decodable, Sendable {
    case image = "IMAGE"
    case video = "VIDEO"
    case audio = "AUDIO"
    case other = "OTHER"
  }

  public let id: String
  public let type: Kind
  public let originalFileName: String
  public let originalMimeType: String?
  /// Base64 SHA-1 of the original, as Immich reports it.
  public let checksum: String
  public let fileCreatedAt: String
  public let localDateTime: String?
  public let thumbhash: String?
  public let isFavorite: Bool
  public let isTrashed: Bool
  public let exifInfo: ImmichExif?
  public let stack: ImmichAssetStack?

  public var captureDate: Date? {
    ImmichDate.parse(exifInfo?.dateTimeOriginal) ?? ImmichDate.parse(fileCreatedAt)
  }

  public var fileExtension: String {
    (originalFileName as NSString).pathExtension.lowercased()
  }
}

public struct ImmichAssetPage: Decodable, Sendable, Equatable {
  public let items: [ImmichAsset]
  public let nextPage: String?
}

struct ImmichSearchResponse: Decodable {
  let assets: ImmichAssetPage
}

public struct ImmichMetadataEntry: Decodable, Sendable, Equatable {
  public let key: String
  /// Only the string-valued fields: other apps' keys on the same asset may hold any JSON.
  public let value: [String: String]
  public let updatedAt: String

  public var updatedDate: Date? { ImmichDate.parse(updatedAt) }

  private enum CodingKeys: String, CodingKey { case key, value, updatedAt }

  private struct AnyKey: CodingKey {
    let stringValue: String
    init?(stringValue: String) { self.stringValue = stringValue }
    var intValue: Int? { nil }
    init?(intValue: Int) { nil }
  }

  public init(from decoder: any Decoder) throws {
    let container = try decoder.container(keyedBy: CodingKeys.self)
    key = try container.decode(String.self, forKey: .key)
    updatedAt = try container.decode(String.self, forKey: .updatedAt)
    let object = try? container.nestedContainer(keyedBy: AnyKey.self, forKey: .value)
    value = (object?.allKeys ?? []).reduce(into: [:]) { fields, field in
      if let text = try? object?.decode(String.self, forKey: field) { fields[field.stringValue] = text }
    }
  }
}

public struct ImmichUploadResult: Decodable, Sendable, Equatable {
  public enum Status: String, Decodable, Sendable {
    case created
    case duplicate
    case replaced
  }

  public let id: String
  public let status: Status
}

struct ImmichStackResponse: Decodable {
  let id: String
}

public enum ImmichThumbnailSize: String, Sendable {
  case thumbnail
  case preview
}

public enum ImmichDate {
  private static let withFraction: ISO8601DateFormatter = {
    let formatter = ISO8601DateFormatter()
    formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
    return formatter
  }()

  private static let plain: ISO8601DateFormatter = {
    let formatter = ISO8601DateFormatter()
    formatter.formatOptions = [.withInternetDateTime]
    return formatter
  }()

  public static func parse(_ string: String?) -> Date? {
    guard let string else { return nil }
    return withFraction.date(from: string) ?? plain.date(from: string)
  }

  public static func format(_ date: Date) -> String {
    withFraction.string(from: date)
  }
}

public enum ImmichError: Error, LocalizedError, Equatable {
  case invalidServerURL(String)
  case unsupportedVersion(ImmichServerVersion)
  case unauthorized
  case missingPermissions([String])
  case http(status: Int, message: String?)

  public var errorDescription: String? {
    switch self {
    case .invalidServerURL(let text):
      return "\"\(text)\" is not a server address. Use the address you open Immich at, such as https://photos.example.com."
    case .unsupportedVersion(let version):
      return "This server runs Immich \(version.description). Maple needs Immich \(ImmichServerVersion.minimumSupported.description) or later."
    case .unauthorized:
      return "Immich did not accept this API key."
    case .missingPermissions(let permissions):
      return "The API key is missing these permissions: \(permissions.joined(separator: ", "))."
    case .http(let status, let message):
      return message.map { "Immich answered \(status): \($0)" } ?? "Immich answered \(status)."
    }
  }
}
