import MapleTheme
import MapleUI
import SwiftUI

/// A Transit pill: filled for the one thing a screen is about, bordered for
/// everything beside it.
package struct BrowsePill: View {
  private let title: String
  private let icon: String?
  private let isFilled: Bool
  private let id: String
  private let action: () -> Void
  @Environment(\.isEnabled) private var isEnabled

  package init(
    _ title: String, icon: String? = nil, isFilled: Bool = false, id: String,
    action: @escaping () -> Void
  ) {
    self.title = title
    self.icon = icon
    self.isFilled = isFilled
    self.id = id
    self.action = action
  }

  package var body: some View {
    let ink = isFilled ? MuiTokens.bg : MuiTokens.textMain
    Button(action: action) {
      HStack(spacing: TransitTokens.space[1]) {
        if let icon { MuiIcon(name: icon, size: .sm, color: ink) }
        Text(title)
          .font(MuiTokens.transitFont(TransitTokens.Typography.label))
          .foregroundStyle(ink)
          .multilineTextAlignment(.center)
      }
      .padding(.horizontal, TransitTokens.space[3] + TransitTokens.space[0])
      .frame(minWidth: TransitTokens.target, minHeight: TransitTokens.target)
      .background {
        if isFilled {
          Capsule().fill(MuiTokens.textMain)
        } else {
          Capsule().strokeBorder(MuiTokens.borderHi, lineWidth: 1)
        }
      }
      .opacity(isEnabled ? 1 : TransitTokens.ink4)
      .contentShape(Capsule())
    }
    .buttonStyle(.plain)
    .accessibilityLabel(title)
    .accessibilityIdentifier(id)
  }
}
