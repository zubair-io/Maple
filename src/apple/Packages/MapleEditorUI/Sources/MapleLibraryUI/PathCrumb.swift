// PathCrumb.swift — the steps both path lines are made of.

import MapleUI
import SwiftUI

/// A step that can be pressed, and the chevron after it.
struct PathCrumb: View {
  let name: String
  let color: Color
  var minWidth: CGFloat? = nil
  let onOpen: () -> Void

  var body: some View {
    HStack(spacing: TransitTokens.space[1]) {
      Button(action: onOpen) {
        Text(name)
          .foregroundStyle(color)
          .lineLimit(1)
          .truncationMode(.middle)
          .frame(minWidth: minWidth, minHeight: TransitTokens.target)
          .contentShape(Rectangle())
      }
      .buttonStyle(.plain)
      .accessibilityLabel("Open \(name)")
      MuiIcon(name: "chevron_right", size: .xs, color: color)
    }
  }
}

/// The last step: where you are, underlined.
struct PathHere: View {
  let name: String

  var body: some View {
    Text(name)
      .fontWeight(.bold)
      .foregroundStyle(MuiTokens.textMain)
      .lineLimit(1)
      .truncationMode(.middle)
      .layoutPriority(1)
      .frame(height: BrowsePathLine.height)
      .overlay(alignment: .bottom) {
        Rectangle().fill(MuiTokens.marker).frame(height: 2)
      }
  }
}
