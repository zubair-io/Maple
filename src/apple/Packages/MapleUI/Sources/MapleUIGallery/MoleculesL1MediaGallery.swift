// MoleculesL1MediaGallery.swift — Molecules L1 tab, catalog §2.7 Media:
// Drag Preview.

import SwiftUI

extension MoleculesL1GallerySection2 {

    var dragPreviewCard: some View {
        GallerySpecimenCard(name: "Drag Preview", purpose: "Ghost shown while dragging", builtFrom: "Image, Badge") {
            HStack(spacing: 20) {
                MuiDragPreview(url: nil)
                MuiDragPreview(url: nil, count: 5)
            }
        }
    }

}
