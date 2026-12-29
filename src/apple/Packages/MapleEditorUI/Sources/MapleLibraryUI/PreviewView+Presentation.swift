// PreviewView+Presentation.swift — Info presentation and top-bleed
// modifiers for `PreviewView` (Fast Preview epic, spec §4; #5435).
//
// Split out of PreviewView.swift for the file-size budget when the preview
// picked up the editor's `FilmstripRail` (#3402). This modifier branches on
// size class so the platform/idiom split stays out of `PreviewView.body`:
// popover / inspector column on regular (Mac/iPad), bottom sheet on compact
// (iPhone).

import MapleLibrary
import SwiftUI

// MARK: - InfoPresentation

/// Info surface: a docked `.inspector` column on regular, bottom sheet on
/// compact — mirroring how `AppShellMacLayout` presents the editor's
/// `DetailPanel` (same modifier, same `.inspectorColumnWidth` clamps) so
/// Preview's pane and the editor's pane read as one thing. Reuses
/// `InfoPanelView` (the S6 panel) directly.
struct InfoPresentation: ViewModifier {
  static let inspectorWidth: CGFloat = 280

  @Binding var isPresented: Bool
  let isRegular: Bool
  let session: EditSession?

  // Sheet / popover content does NOT inherit custom `EnvironmentKey`
  // values from the presenter the way an inline child does, so #2518's
  // reveal-folder action (clickable path row) is re-injected onto the
  // presented content below. An inspector's content is part of the view
  // tree rather than a separate presentation, so it would inherit it
  // anyway — the explicit re-injection just keeps the regular/compact
  // branches from diverging in a way a later reader has to re-derive.
  @Environment(\.revealFolderAction) private var revealFolder
  // #2638 — the filename row's rename affordance needs the same
  // re-injection across this inspector/sheet/popover boundary.
  @Environment(\.assetRename) private var assetRename
  @Environment(\.libraryHostSlots) private var hostSlots
  @Environment(\.initialHistogram) private var initialHistogram

  func body(content: Content) -> some View {
    if isRegular {
      #if os(iOS)
        // A native inspector changes the measured width of the Preview it
        // modifies. At Duo widths that can cross the sheet/pane breakpoint,
        // causing the Info surface to close as soon as it opens. Keep the
        // pane inside the fixed outer geometry instead.
        HStack(spacing: 0) {
          content
            .frame(maxWidth: .infinity, maxHeight: .infinity)
          if isPresented {
            InfoPanelView(session: session, isInsideSheet: false, showsHistogram: false)
              .environment(\.revealFolderAction, revealFolder)
              .environment(\.assetRename, assetRename)
              .environment(\.libraryHostSlots, hostSlots)
              .environment(\.initialHistogram, initialHistogram)
              .frame(width: Self.inspectorWidth)
              .frame(maxHeight: .infinity)
          }
        }
      #else
        content
          .inspector(isPresented: $isPresented) {
            InfoPanelView(
              session: session,
              isInsideSheet: false,
              showsHistogram: false
            )
            .environment(\.revealFolderAction, revealFolder)
            .environment(\.assetRename, assetRename)
            .environment(\.libraryHostSlots, hostSlots)
            .environment(\.initialHistogram, initialHistogram)
            // Same clamps `AppShellMacLayout` applies to the
            // editor's `DetailPanel` inspector.
            .inspectorColumnWidth(min: 240, ideal: 280, max: 360)
          }
      #endif
    } else {
      #if os(iOS)
        content.sheet(isPresented: $isPresented) {
          InfoPanelView(
            session: session,
            isInsideSheet: false,
            showsHistogram: false
          )
          .environment(\.revealFolderAction, revealFolder)
          .environment(\.assetRename, assetRename)
          .environment(\.libraryHostSlots, hostSlots)
          .environment(\.initialHistogram, initialHistogram)
          .presentationDetents([.medium, .large])
        }
      #else
        content.popover(isPresented: $isPresented, arrowEdge: .bottom) {
          InfoPanelView(session: session, isInsideSheet: false)
            .frame(width: 320, height: 480)
            .environment(\.revealFolderAction, revealFolder)
            .environment(\.assetRename, assetRename)
            .environment(\.libraryHostSlots, hostSlots)
            .environment(\.initialHistogram, initialHistogram)
        }
      #endif
    }
  }
}

/// The editor's full-bleed top (#5435): the photo runs behind the floating
/// header. The Mac hides its window toolbar and extends under it; the iPad
/// pane shell hides its navigation bar but keeps the status-bar inset. The
/// iPhone shell's own navigation stack already hides its bar for Preview.
struct PreviewTopBleed: ViewModifier {
  let isPhoneShell: Bool

  func body(content: Content) -> some View {
    #if os(macOS)
      content
        .ignoresSafeArea(edges: .top)
        .toolbar(.hidden, for: .windowToolbar)
    #else
      if isPhoneShell {
        content
      } else {
        content.toolbar(.hidden, for: .navigationBar)
      }
    #endif
  }
}

/// The room a host keeps free at the foot, for a bar of its own. The Mac's
/// Info column is a system split view, which doesn't pass it on.
struct PreviewHostFoot: ViewModifier {
  let height: CGFloat

  func body(content: Content) -> some View {
    #if os(macOS)
      content.safeAreaPadding(.bottom, height)
    #else
      content
    #endif
  }
}
