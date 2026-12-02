// MoleculesL2EnrichmentGallery.swift — Molecules L2 tab, catalog §3
// enrichment group: Keyword Row.

import SwiftUI

extension MoleculesL2GallerySection {

    var keywordRowCard: some View {
        GallerySpecimenCard(name: "Keyword Row", purpose: "Editable tag chips", builtFrom: "Chip Row, Input") {
            MuiKeywordRow(keywords: [MuiChip(id: "1", label: "landscape"), MuiChip(id: "2", label: "wildlife")])
        }
    }
}
