// OrganismsEditingSurfacesGalleryB.swift — Organisms §4.5 (Editing
// surfaces), the last one: Preview Surface. See OrganismsGallerySection.swift
// for the tab this feeds into, and OrganismsEditingSurfacesGalleryA.swift
// for the first five.

import SwiftUI

struct OrganismsEditingSurfacesGalleryB: View {
    var body: some View {
        VStack(alignment: .leading, spacing: MuiTokens.spacingMd) {
            GallerySpecimenCard(name: "Preview Surface", purpose: "Full-screen media preview", builtFrom: "Page Header, Filmstrip, Preview Image, Video Player, Toolbar") { PreviewSurfaceDemo() }
        }
    }
}

private struct PreviewSurfaceDemo: View {
    @State private var active: String? = "1"
    var body: some View {
        MuiPreviewSurface(
            items: [
                MuiPreviewSurfaceItem(id: "1", kind: .image, url: nil, alt: "Iceland glacier"),
                MuiPreviewSurfaceItem(id: "2", kind: .video, url: nil, alt: "Trip clip"),
            ],
            activeId: $active, title: "IMG_0042.dng"
        )
        .frame(width: 300, height: 260)
    }
}
