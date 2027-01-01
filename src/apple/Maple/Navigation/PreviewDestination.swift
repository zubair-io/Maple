// PreviewDestination.swift — iPhone wrapper for the fast Preview surface
// (Fast Preview epic §1/§4).
//
// Sibling of `EditorDestination`. On the Library tab it is drawn by the
// `PreviewHero` overlay (`PhoneShell`) with the grid live beneath. It
// hands the current-folder asset list, the browse source, and the session
// cache to `PreviewView` and wires:
//   • back / pull-down → `onClose` / `onPullDownCommitted` (the host closes)
//   • Edit             → push `.edit(asset)` onto the stack (→ EditorDestination)
//   • prev/next        → swap the shown asset in place (no push) and keep the
//                        browse VM's `selectedID` in sync so a later Edit /
//                        return-to-grid lands on the right asset.
//
// Preview deliberately does NOT create a render session. It reuses whatever
// `EditSession` the grid already primed (via `ensureSession`) for Flag/Info;
// `PreviewView` primes a pipeline-free one on demand if none exists. The heavy
// editor session is built by `EditorDestination` only once Edit is tapped.

#if os(iOS)

  import SwiftUI
  import MapleLibraryUI
  import MapleCore

  struct PreviewDestination: View {
    /// The asset first pushed. Local navigation (swipe / arrow / filmstrip)
    /// updates `shownID`; the displayed asset is resolved from `assets`.
    let asset: AssetRef
    /// Ordered assets in the current folder — filmstrip contents + prev/next
    /// domain. Sourced from `BrowseViewModel.assets` at push time.
    let assets: [AssetRef]
    /// Browse source for sourceless thumbnail resolution (PhotoKit / SMB).
    let source: (any ImageSource)?
    @Binding var sessions: [AssetRef.ID: EditSession]
    let onClose: () -> Void
    /// The folders down to the photo's own, for the path line; empty where
    /// the source has none, and then `folderTitle` names it.
    let folders: [URL]
    let folderTitle: String
    let onOpenFolder: (URL) -> Void
    /// A pull-down committed with the photo at `fromRect` (window space);
    /// the host runs the hero close. `nil` → `onClose` directly.
    var onPullDownCommitted: ((CGRect?) -> Void)? = nil
    /// See `PreviewView.chromeRevealed`.
    var chromeRevealed: Bool = true

    /// Push the editor for `asset` onto the same NavigationStack. Wired by
    /// `PhoneLibraryView` to append `.edit(asset)` to `libraryPath`.
    let onEdit: (AssetRef) -> Void
    /// Keep the browse VM's selection in sync as Preview navigates siblings, so
    /// the grid + a subsequent editor open track the visible asset.
    let onSelectionChanged: (AssetRef) -> Void
    /// The id currently shown — starts at the pushed `asset`, moves on
    /// swipe / arrow / filmstrip. Kept local so prev/next never pushes a new
    /// stack entry (spec §4: navigation swaps the preview in place).
    @State private var shownID: AssetRef.ID?
    /// Cross-build identity of the shown asset (#4714): a sibling list
    /// rebuilt from a folder reload carries fresh `id`s, and resolving
    /// by `stableID` keeps the pager on the same photo instead of snapping
    /// back to the pushed one.
    @State private var shownStableID: String?
    @State private var isClosing = false
    private var shownAsset: AssetRef {
      assets.first { $0.id == shownID }
        ?? shownStableID.flatMap { stable in assets.first { $0.stableID == stable } }
        ?? asset
    }

    var body: some View {
      PreviewView(
        asset: shownAsset,
        assets: assets,
        source: source,
        sessions: $sessions,
        onDismiss: close,
        onPullDownCommitted: onPullDownCommitted,
        chromeRevealed: chromeRevealed,
        onEdit: onEdit,
        onSelectAsset: { next in
          shownID = next.id
          shownStableID = next.stableID
          onSelectionChanged(next)
        }
      )
      .photoPathLine(
        PhotoPath(
          folders: folders, folderTitle: folderTitle, photo: shownAsset.displayName,
          onFolder: { folder in
            if let folder { onOpenFolder(folder) } else { close() }
          })
      )
      .task(id: asset.id) {
        // Land on the pushed asset. `.task(id:)` only fires on an actual
        // `asset.id` change (or initial appearance), so this is safe to run
        // unconditionally — a guard would leave `shownID` stale if the
        // parent re-pushed a different asset while this view was still on
        // screen (jules review).
        shownID = asset.id
        shownStableID = asset.stableID
      }
    }

    private func close() {
      guard !isClosing else { return }
      isClosing = true
      onClose()
    }
  }

#endif
