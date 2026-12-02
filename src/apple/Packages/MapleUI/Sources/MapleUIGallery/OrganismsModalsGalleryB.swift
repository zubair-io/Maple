// OrganismsModalsGalleryB.swift — Organisms §4.4 (Modals), the last one:
// Result Report. See OrganismsGallerySection.swift for the tab this feeds into,
// and OrganismsModalsGalleryA.swift for the first seven.

import SwiftUI

struct OrganismsModalsGalleryB: View {
    var body: some View {
        VStack(alignment: .leading, spacing: MuiTokens.spacingMd) {
            GallerySpecimenCard(name: "Result Report", purpose: "Per-item batch outcome", builtFrom: "List Row, Badge, Empty State") { ResultReportModalDemo() }
        }
    }
}

private struct ResultReportModalDemo: View {
    @State private var open = false
    var body: some View {
        ZStack {
            MuiButton(label: "Open Result Report", variant: .secondary) { open = true }
            MuiResultReportModal(
                isPresented: open, contained: true,
                results: [
                    MuiResultItem(id: "1", label: "IMG_0042.dng", status: .success),
                    MuiResultItem(id: "2", label: "IMG_0043.dng", status: .error, detail: "Disk full"),
                ],
                dismissed: { open = false }
            )
        }
        .frame(height: 300)
    }
}
