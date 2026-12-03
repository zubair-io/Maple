// InfoPanelView.swift — Responsive-program S6 Info content.
//
// Spec: docs/design/responsive-program/s6-info-inspector.md.
// Tracking ticket: #621 (closes via PR). Epic: #577.
//
// One component, two slots:
//   • Phone bottom sheet (S1c `.mapleBottomSheet`) triggered by the `i`
//     icon in the Editor (S5) header. `isInsideSheet = true` shows the
//     sheet's own header (close X) since the bottom sheet has no chrome
//     beyond the grab handle.
//   • Tablet / desktop right inspector pane (existing `DetailPanel` Info
//     tab). `isInsideSheet = false` drops the header because the tab
//     itself already says "Info". Pane visibility is driven by the
//     existing `cm.detailHidden` persistence key.
//
// Sections (in order):
//   1. RatingFlagsRow      — pick/unflag/reject pill row + 5-star tap row.
//   2. HistogramBlock      — live RGB curves from the on-device Rust core
//                            (placeholder only for non-RAW / no source).
//   3. CameraLocationGrid  — Body / Lens / Aperture / Shutter / ISO / Focal /
//                            Coords. Pulled from ImageMetadataReader EXIF
//                            entries, async-loaded into @State.
//   4. KeywordChipsRow     — editable via `EditSession.setKeywords` (#632).
//                            Tap a chip to remove; tap `+ Add` to dock an
//                            inline TextField, submit on Return.
//
// Field-name notes (PR #609 review):
//   • `CullingState.stars` (NOT `starCount`).
//   • `AssetRef.displayName` (NOT `filename`).
//   • `EditSession.setKeywords(_:)` replaces the full list — there's no
//     `addKeyword`/`removeKeyword` (the chip row diffs against the live
//     `session.culling.keywords` and rewrites the full list on change).
//
// Phone consumer (when S5 Editor lands):
//
//   content
//       .mapleBottomSheet(isPresented: $isInfoOpen) {
//           InfoPanelView(session: editorSession, isInsideSheet: true) {
//               isInfoOpen = false
//           }
//       }
//
// Tablet/desktop consumer (this PR):
//
//   case .info:
//       InfoPanelView(session: session, isInsideSheet: false)

import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

// MARK: - InfoPanelView

public struct InfoPanelView: View {
  /// The active editing session. `nil` when no image is selected — the
  /// panel stays visible with disabled / em-dash content so the layout
  /// doesn't jump.
  let session: EditSession?

  /// `true` on the phone bottom sheet — renders the sheet's own header
  /// (title + close X). `false` in the right-pane inspector slot, where
  /// the parent tab bar already labels the panel "Info".
  let isInsideSheet: Bool

  /// Preview keeps rating and flag editing but can omit the live histogram,
  /// which belongs to the develop surface and would be wasteful to start for
  /// a fast cached-preview navigation session.
  var showsHistogram: Bool = true

  /// Phone-only dismiss callback for the sheet's close X. Ignored when
  /// `isInsideSheet == false`. Defaults to a no-op so the desktop slot
  /// can omit it entirely.
  var onClose: () -> Void = {}

  public init(
    session: EditSession?,
    isInsideSheet: Bool,
    showsHistogram: Bool = true,
    onClose: @escaping () -> Void = {}
  ) {
    self.session = session
    self.isInsideSheet = isInsideSheet
    self.showsHistogram = showsHistogram
    self.onClose = onClose
  }

  @Environment(\.libraryHostSlots) private var hostSlots

  private var asset: AssetRef? { session?.asset }

  public var body: some View {
    ScrollView {
      VStack(alignment: .leading, spacing: MapleTokens.Spacing.sectionGap) {
        if isInsideSheet {
          InfoSheetHeader(onClose: onClose)
        }
        AssetFilenameRow(session: session)
        StackFilesRow(stack: asset?.stack)
        if let session, let error = session.sidecarError {
          MuiBanner(
            variant: .error,
            message: session.sidecarLoadFailed
              ? "Can't read this photo's XMP sidecar. Ratings, flags, and keywords are unavailable. Check the sidecar or connection, then reopen the photo."
              : "Changes to this photo could not be saved. \(error.localizedDescription)"
          )
          .accessibilityIdentifier("info-panel-sidecar-error")
        }
        RatingFlagsRow(session: session)
        if let session, let error = session.sidecarError {
          VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 6) {
              MuiIcon(name: "warning", size: .sm, filled: true)
              Text(
                session.hasLoadedSidecar
                  ? "Changes could not be saved" : "Photo settings could not be loaded")
            }
            .font(.subheadline.weight(.semibold))
            .accessibilityIdentifier("sidecar-save-error")
            Text(error.localizedDescription)
              .font(.caption)
            if session.hasLoadedSidecar {
              Button("Retry Save") {
                Task { try? await session.flushPendingSidecarWriteConfirmed() }
              }
              .buttonStyle(.bordered)
              .accessibilityIdentifier("sidecar-save-retry")
            }
          }
          .foregroundStyle(.red)
        }
        if showsHistogram {
          HistogramBlock(session: session)
        }
        CameraLocationGrid(asset: session?.asset, cameraSupport: session?.cameraSupport)
        KeywordChipsRow(session: session)
        if let asset, let infoAccessory = hostSlots.infoAccessory {
          infoAccessory(asset)
        }
      }
      .padding(MapleTokens.Spacing.panelInset)
      // 16pt bottom inset on the sheet so the last chip row clears the
      // home indicator on iPhone with edge-to-edge presentation.
      .padding(.bottom, isInsideSheet ? 16 : 0)
      .frame(maxWidth: .infinity, alignment: .leading)
    }
    .background(MapleTokens.sidebar)
    .accessibilityIdentifier("info-panel")
  }
}

// MARK: - InfoSheetHeader

/// Sheet-local title + close X. Only rendered when `isInsideSheet == true`
/// (the bottom-sheet primitive provides only a grab handle; everything else
/// is the content's job).
struct InfoSheetHeader: View {
  let onClose: () -> Void

  var body: some View {
    HStack {
      Text("Info")
        .font(MapleTokens.Typography.sheetTitle)
        .foregroundStyle(MapleTokens.textMain)
      Spacer()
      Button(action: onClose) {
        MuiIcon(name: "close", size: .xs)
          .font(.system(size: 14, weight: .medium))
          .foregroundStyle(MapleTokens.textMuted)
          .frame(width: 28, height: 28)
          .contentShape(Rectangle())
      }
      .buttonStyle(.plain)
      .accessibilityLabel("Close")
      .accessibilityIdentifier("info-panel-close")
    }
    // Subtle bottom rule keeps the title visually anchored when scroll
    // content slides under it.
    .padding(.bottom, 4)
    .overlay(alignment: .bottom) {
      Rectangle()
        .fill(MapleTokens.border)
        .frame(height: 0.5)
    }
  }
}

// MARK: - Previews

#Preview("InfoPanelView — sheet slot (no session)") {
  InfoPanelView(session: nil, isInsideSheet: true)
    .frame(width: 380, height: 600)
    .background(MapleTokens.bg)
}

#Preview("InfoPanelView — inspector slot (no session)") {
  InfoPanelView(session: nil, isInsideSheet: false)
    .frame(width: 280, height: 600)
    .background(MapleTokens.bg)
}
