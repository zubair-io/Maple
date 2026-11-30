import Foundation

/// ISO-8601 parsing that accepts both the fractional-second and the plain
/// whole-second form, which Foundation's `.iso8601` strategy alone does not.
package enum ISO8601FlexibleDateDecoding {
    private static let withFractional: ISO8601DateFormatter = {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return f
    }()
    private static let plain: ISO8601DateFormatter = {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime]
        return f
    }()

    /// Returns nil if neither form parses.
    package static func date(from raw: String) -> Date? {
        withFractional.date(from: raw) ?? plain.date(from: raw)
    }
}
