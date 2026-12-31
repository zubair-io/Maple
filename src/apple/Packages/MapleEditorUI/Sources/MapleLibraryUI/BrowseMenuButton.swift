import MapleTheme
import MapleUI
import SwiftUI

/// A line of a browse menu. The current choice is bold with a maple dot.
struct BrowseMenuButton: View {
  let name: String
  var icon: String? = nil
  var isCurrent = false
  var isEnabled = true
  var trailing: String? = nil
  let action: () -> Void

  var body: some View {
    Button(action: action) {
      HStack {
        if let icon {
          MuiIcon(name: icon, size: .sm)
            .foregroundStyle(MuiTokens.textMain.opacity(TransitTokens.ink2))
            .accessibilityHidden(true)
        }
        Text(name)
          .font(MuiTokens.transitFont(TransitTokens.Typography.body))
          .fontWeight(isCurrent ? .bold : .regular)
          .foregroundStyle(MuiTokens.textMain.opacity(isEnabled ? 1 : TransitTokens.ink4))
        Spacer(minLength: TransitTokens.space[4])
        if let trailing {
          Text(trailing)
            .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
            .foregroundStyle(MuiTokens.textMuted)
        }
        Circle().fill(isCurrent ? MuiTokens.marker : .clear)
          .frame(width: TransitTokens.space[1] - 2, height: TransitTokens.space[1] - 2)
      }
      .padding(.horizontal, TransitTokens.space[3])
      .frame(minHeight: TransitTokens.target)
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .disabled(!isEnabled)
    .accessibilityLabel(trailing.map { "\(name), \($0)" } ?? name)
    .accessibilityAddTraits(isCurrent ? .isSelected : [])
  }
}

struct BrowseMenuDivider: View {
  var body: some View {
    Rectangle().fill(MuiTokens.border).frame(height: 1)
      .padding(.vertical, TransitTokens.space[1])
      .padding(.horizontal, TransitTokens.space[3])
  }
}
