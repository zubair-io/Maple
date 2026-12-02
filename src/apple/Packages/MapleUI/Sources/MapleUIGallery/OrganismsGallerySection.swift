// OrganismsGallerySection.swift — Organisms tab: specimen cards for the
// organisms Maple's apps use (Navigation, Inspectors & panels, Modals,
// Editing surfaces). Card bodies are split across
// OrganismsNavigationGallery.swift / OrganismsPanelsGalleryA.swift /
// OrganismsPanelsGalleryB.swift / OrganismsModalsGalleryA.swift /
// OrganismsEditingSurfacesGalleryA.swift (this type's sibling structs).

import SwiftUI

struct OrganismsGallerySection: View {
    var body: some View {
        VStack(alignment: .leading, spacing: MuiTokens.spacingLg) {
            MuiText("Organisms", variant: .eyebrow, color: .muted)

            sectionHeader("4.2 Navigation")
            OrganismsNavigationGallery()

            sectionHeader("4.3 Inspectors & panels")
            OrganismsPanelsGalleryA()
            OrganismsPanelsGalleryB()

            sectionHeader("4.4 Modals")
            OrganismsModalsGalleryA()

            sectionHeader("4.5 Editing surfaces")
            OrganismsEditingSurfacesGalleryA()
        }
    }

    private func sectionHeader(_ label: String) -> some View {
        MuiText(label, variant: .toolLabel, color: .muted)
    }
}

#Preview {
    ScrollView {
        OrganismsGallerySection().padding()
    }
    .background(MuiTokens.bg)
}
