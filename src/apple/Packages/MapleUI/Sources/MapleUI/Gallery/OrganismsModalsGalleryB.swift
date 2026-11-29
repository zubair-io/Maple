// OrganismsModalsGalleryB.swift — Organisms §4.4 (Modals), remaining four:
// Share, Template Gallery, Card Detail, Result Report. See OrganismsGallerySection.swift for the tab this feeds into,
// and OrganismsModalsGalleryA.swift for the first seven.

import SwiftUI

struct OrganismsModalsGalleryB: View {
    var body: some View {
        VStack(alignment: .leading, spacing: MuiTokens.spacingMd) {
            GallerySpecimenCard(name: "Share", purpose: "Manage members and access", builtFrom: "Avatar Group, Form Field, List Row") { ShareModalDemo() }
            GallerySpecimenCard(name: "Template Gallery", purpose: "Browse and apply templates", builtFrom: "Card, Search Bar, Empty State") { TemplateGalleryModalDemo() }
            GallerySpecimenCard(name: "Card Detail", purpose: "Expanded board-card editor", builtFrom: "Form Field, Chip Row, Rich Text Editor") { CardDetailModalDemo() }
            GallerySpecimenCard(name: "Result Report", purpose: "Per-item batch outcome", builtFrom: "List Row, Badge, Empty State") { ResultReportModalDemo() }
        }
    }
}

private struct ShareModalDemo: View {
    @State private var open = false
    @State private var invite = ""
    var body: some View {
        ZStack {
            MuiButton(label: "Open Share", variant: .secondary) { open = true }
            MuiShareModal(
                isPresented: open, contained: true,
                members: [MuiShareMember(id: "1", name: "Ada Lovelace", role: "Editor")],
                inviteValue: $invite, dismissed: { open = false }
            )
        }
        .frame(height: 300)
    }
}

private struct TemplateGalleryModalDemo: View {
    @State private var open = false
    @State private var search = ""
    var body: some View {
        ZStack {
            MuiButton(label: "Open Template Gallery", variant: .secondary) { open = true }
            MuiTemplateGalleryModal(
                isPresented: open, contained: true,
                templates: [
                    MuiGalleryTemplate(id: "1", name: "Moody Landscape", thumbnailUrl: nil, category: "Landscape"),
                    MuiGalleryTemplate(id: "2", name: "Portrait Warm", thumbnailUrl: nil, category: "Portrait"),
                ],
                search: $search, dismissed: { open = false }
            )
        }
        .frame(height: 320)
    }
}

private struct CardDetailModalDemo: View {
    @State private var open = false
    @State private var title = "Retouch hero shot"
    @State private var priority: String? = "high"
    @State private var bodyText = "Client wants the sky punchier."
    var body: some View {
        ZStack {
            MuiButton(label: "Open Card Detail", variant: .secondary) { open = true }
            MuiCardDetailModal(
                isPresented: open, contained: true, title: $title,
                selectedPriority: $priority, bodyText: $bodyText, dismissed: { open = false }
            )
        }
        .frame(height: 360)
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
