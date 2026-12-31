import Foundation

extension BatchMetadataViewModel {
  /// Detect which fields are mixed (differ across assets) and compute the
  /// common value (set only when all assets agree on a non-nil value).
  /// `keywordSets` is parallel to `metadatas` — the keywords from each asset's
  /// culling state, read alongside the IPTC/EXIF block.
  /// `cullingSets` carries the full CullingState for rating / flag /
  /// hidden / color-label detection.
  static func detectMixed(
    metadatas: [XmpMetadata],
    keywordSets: [[String]],
    cullingSets: [CullingState]
  ) -> (common: XmpMetadata, mixed: Set<MetadataFieldKey>) {
    var common = XmpMetadata()
    var mixed = Set<MetadataFieldKey>()

    func checkString(
      _ keyPath: KeyPath<XmpMetadata, String?>,
      _ setPath: WritableKeyPath<XmpMetadata, String?>,
      _ key: MetadataFieldKey
    ) {
      let values = metadatas.map { $0[keyPath: keyPath] }
      let first = values.first ?? nil
      if values.allSatisfy({ $0 == first }) {
        common[keyPath: setPath] = first
      } else {
        mixed.insert(key)
      }
    }

    func checkDouble(
      _ keyPath: KeyPath<XmpMetadata, Double?>,
      _ setPath: WritableKeyPath<XmpMetadata, Double?>,
      _ key: MetadataFieldKey
    ) {
      let values = metadatas.map { $0[keyPath: keyPath] }
      let first = values.first ?? nil
      if values.allSatisfy({ $0 == first }) {
        common[keyPath: setPath] = first
      } else {
        mixed.insert(key)
      }
    }

    func checkCopyright() {
      let values = metadatas.map { $0.copyrightStatus }
      let first = values.first ?? nil
      if values.allSatisfy({ $0 == first }) {
        common.copyrightStatus = first
      } else {
        mixed.insert(.copyrightStatus)
      }
    }

    func checkKeywords() {
      let first = keywordSets.first ?? []
      if !keywordSets.allSatisfy({ $0 == first }) {
        mixed.insert(.keywords)
      }
      // common keywords are stored in commonKeywords on the VM, not in XmpMetadata.
    }

    checkDouble(\.gpsLatitude, \.gpsLatitude, .gpsLatitude)
    checkDouble(\.gpsLongitude, \.gpsLongitude, .gpsLongitude)
    checkDouble(\.gpsAltitude, \.gpsAltitude, .gpsAltitude)
    checkString(\.dateTimeOriginal, \.dateTimeOriginal, .dateTimeOriginal)
    checkString(\.timeZone, \.timeZone, .timeZone)
    checkString(\.sublocation, \.sublocation, .sublocation)
    checkString(\.city, \.city, .city)
    checkString(\.state, \.state, .state)
    checkString(\.country, \.country, .country)
    checkString(\.countryCode, \.countryCode, .countryCode)
    checkString(\.title, \.title, .title)
    checkString(\.caption, \.caption, .caption)
    checkString(\.headline, \.headline, .headline)
    checkKeywords()
    checkString(\.instructions, \.instructions, .instructions)
    checkString(\.creator, \.creator, .creator)
    checkString(\.creatorJobTitle, \.creatorJobTitle, .creatorJobTitle)
    checkString(\.copyrightNotice, \.copyrightNotice, .copyrightNotice)
    checkCopyright()
    checkString(\.usageTerms, \.usageTerms, .usageTerms)
    checkString(\.credit, \.credit, .credit)
    checkString(\.source, \.source, .source)

    // Rating (stars)
    let firstStars = cullingSets.first?.stars ?? 0
    if !cullingSets.allSatisfy({ $0.stars == firstStars }) {
      mixed.insert(.rating)
    }

    // Flag
    let firstFlag = cullingSets.first?.flag ?? .none
    if !cullingSets.allSatisfy({ $0.flag == firstFlag }) {
      mixed.insert(.flag)
    }

    // Hidden. No `?? false` coercion here: comparing against a coerced
    // non-optional baseline would report a single-element (or
    // all-untouched) set as "mixed" the moment the shared value is nil,
    // since `nil != .some(false)`.
    let firstHidden = cullingSets.first?.hidden
    if !cullingSets.allSatisfy({ $0.hidden == firstHidden }) {
      mixed.insert(.hidden)
    }

    // Color label. Optional-to-optional comparison, like `hidden`: an
    // all-unlabelled selection agrees on nil and must not read as mixed.
    let firstColorLabel = cullingSets.first?.colorLabel
    if !cullingSets.allSatisfy({ $0.colorLabel == firstColorLabel }) {
      mixed.insert(.colorLabel)
    }

    return (common, mixed)
  }
}
