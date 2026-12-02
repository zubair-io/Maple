// OrganismsModalsGalleryA.swift — Organisms §4.4 (Modals): Move To. See
// OrganismsGallerySection.swift for the tab this feeds into.
//
// The modal demo defaults `open = false` and renders `contained: true`:
// the card shows a trigger button and boxes the opened shell to the card's
// own frame instead of the whole screen.

import SwiftUI

struct OrganismsModalsGalleryA: View {
    var body: some View {
        VStack(alignment: .leading, spacing: MuiTokens.spacingMd) {
            GallerySpecimenCard(name: "Move To", purpose: "Tree destination picker", builtFrom: "Tree Row, Search Bar, Button") { MoveToModalDemo() }
        }
    }
}

private struct MoveToModalDemo: View {
    @State private var open = false
    @State private var selected: String?
    var body: some View {
        ZStack {
            MuiButton(label: "Open Move To", variant: .secondary) { open = true }
            MuiMoveToModal(
                isPresented: open, contained: true,
                nodes: [
                    MuiMoveToTreeNode(id: "trips", parentId: nil, name: "Trips", depth: 0, hasChildren: true),
                    MuiMoveToTreeNode(id: "iceland", parentId: "trips", name: "Iceland 2026", depth: 1, hasChildren: false),
                ],
                selectedId: $selected, dismissed: { open = false }
            )
        }
        .frame(height: 280)
    }
}

