import MapleLibraryUI
import MapleTheme
import MapleUI
import SwiftUI

/// One large Light sentence, and a smaller line that says what it means.
struct DroneMessage: View {
  let title: String
  var detail: String?

  /// Large type would otherwise break "Wi-Fi" at its hyphen.
  private static func unbroken(_ title: String) -> String {
    title.replacingOccurrences(of: "Wi-Fi", with: "Wi\u{2060}-\u{2060}Fi")
  }

  var body: some View {
    VStack(alignment: .leading, spacing: TransitTokens.space[2]) {
      Text(Self.unbroken(title))
        .font(MuiTokens.transitFont(TransitTokens.Typography.title, relativeTo: .title))
        .tracking(TransitTokens.Typography.title.tracking * TransitTokens.Typography.title.size)
        .foregroundStyle(MuiTokens.textMain)
        .accessibilityAddTraits(.isHeader)
      if let detail, !detail.isEmpty { DroneDetail(text: detail) }
    }
    .fixedSize(horizontal: false, vertical: true)
    .frame(maxWidth: 560, alignment: .leading)
  }
}

struct DroneDetail: View {
  let text: String

  var body: some View {
    Text(text)
      .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
      .lineSpacing(TransitTokens.space[0])
      .foregroundStyle(MuiTokens.textMuted)
      .fixedSize(horizontal: false, vertical: true)
      .frame(maxWidth: 560, alignment: .leading)
  }
}

/// A fact with its sign in a column of its own.
struct DroneFact<Sign: View>: View {
  let text: Text
  var detail: String?
  @ViewBuilder let sign: Sign

  var body: some View {
    HStack(alignment: .firstTextBaseline, spacing: TransitTokens.space[2]) {
      sign
        .frame(width: TransitTokens.space[3] + TransitTokens.space[0])
        .accessibilityHidden(true)
      VStack(alignment: .leading, spacing: 0) {
        text
          .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
          .foregroundStyle(MuiTokens.textMain)
        if let detail {
          Text(detail)
            .font(MuiTokens.transitFont(TransitTokens.Typography.value))
            .foregroundStyle(MuiTokens.textMuted)
        }
      }
    }
    .accessibilityElement(children: .combine)
  }
}

/// Something still going on, said beside words that name it.
struct DroneWaitingDot: View {
  var body: some View {
    Circle().fill(MuiTokens.changed)
      .frame(width: TransitTokens.space[1], height: TransitTokens.space[1])
      .alignmentGuide(.firstTextBaseline) { $0[.bottom] }
  }
}

struct DroneLink: View {
  let title: String
  let id: String
  let action: () -> Void

  var body: some View {
    Button(action: action) {
      Text(title)
        .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
        .underline()
        .foregroundStyle(MuiTokens.textMuted)
        .multilineTextAlignment(.leading)
        .frame(minWidth: TransitTokens.target, minHeight: TransitTokens.target)
        .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel(title)
    .accessibilityIdentifier(id)
  }
}

struct DroneProgressLine: View {
  let fraction: Double
  let label: String

  var body: some View {
    Rectangle().fill(MuiTokens.border)
      .overlay(alignment: .leading) {
        Rectangle().fill(MuiTokens.active)
          .scaleEffect(x: min(max(fraction, 0), 1), anchor: .leading)
      }
      .frame(height: 2)
      .accessibilityElement()
      .accessibilityLabel(label)
      .accessibilityValue(fraction.formatted(.percent.precision(.fractionLength(0))))
  }
}

/// Buttons beside each other, or under each other where they don't fit.
struct DroneActions<Content: View>: View {
  @ViewBuilder let content: Content

  var body: some View {
    ViewThatFits(in: .horizontal) {
      HStack(spacing: TransitTokens.space[2]) { content }
      VStack(alignment: .leading, spacing: TransitTokens.space[2]) { content }
    }
  }
}
