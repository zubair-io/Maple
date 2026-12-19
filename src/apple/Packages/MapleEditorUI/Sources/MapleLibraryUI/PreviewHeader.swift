// PreviewHeader.swift — Preview's floating header on iPhone and iPad: back,
// the file name, then Play for a Live Photo, Edit and Info.

import MapleCanvasUI
import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

struct PreviewHeader: View {
  let asset: AssetRef
  @Binding var playsMotionClip: Bool
  @Binding var isInfoOpen: Bool
  let onBack: () -> Void
  let onEdit: () -> Void

  var body: some View {
    FloatingImageHeader(
      identifierPrefix: "preview",
      onBack: onBack
    ) {
      Text(asset.displayName)
        .font(.system(size: 16, weight: .medium))
        .lineLimit(1)
        .truncationMode(.middle)
        .padding(.horizontal, 12)
        .accessibilityIdentifier("preview-filename")
    } trailing: {
      if PreviewMotionClip.hasClip(for: asset) {
        Button {
          playsMotionClip.toggle()
        } label: {
          Image(systemName: playsMotionClip ? "stop.circle" : "play.circle")
            .font(.system(size: 22))
            .frame(minWidth: 44, minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .foregroundStyle(ProTokens.text)
        .accessibilityLabel(
          playsMotionClip ? "Show still photo" : PreviewMotionClip.playLabel
        )
        .accessibilityIdentifier("preview-motion")
      }

      Button(action: onEdit) {
        Image(systemName: "pencil")
          .font(.system(size: 22))
          .frame(minWidth: 44, minHeight: 44)
          .contentShape(Rectangle())
      }
      .buttonStyle(.plain)
      .foregroundStyle(ProTokens.text)
      .accessibilityLabel("Edit photo")
      .accessibilityIdentifier("preview-edit")

      Button {
        isInfoOpen.toggle()
      } label: {
        Image(systemName: "info.circle")
          .font(.system(size: 22))
          .frame(minWidth: 44, minHeight: 44)
          .contentShape(Rectangle())
      }
      .buttonStyle(.plain)
      .foregroundStyle(ProTokens.text)
      .accessibilityLabel("Photo information")
      .accessibilityAddTraits(
        isInfoOpen ? .isSelected : []
      )
      .accessibilityIdentifier("preview-info")
    }
  }
}
