// TemplatesGallerySection.swift — Templates tab: the Overlay Shell
// template (catalog §5), hosted as a fixed-size, dark-chip instance with
// labeled placeholder blocks standing in for its regions. It renders via
// its `contained` input so it stays inside the card instead of covering
// the gallery screen.

import SwiftUI

struct TemplatesGallerySection: View {
    private let columns = [GridItem(.adaptive(minimum: 260), spacing: MuiTokens.spacingMd, alignment: .top)]

    var body: some View {
        VStack(alignment: .leading, spacing: MuiTokens.spacingLg) {
            MuiText("Templates", variant: .eyebrow, color: .muted)
            LazyVGrid(columns: columns, alignment: .leading, spacing: MuiTokens.spacingMd) {
                overlayShellCard
            }
        }
    }

    private var overlayShellCard: some View {
        GallerySpecimenCard(name: "Overlay Shell", purpose: "Scrim · Header · Body · Footer, sm/md/lg/full") {
            MuiOverlayShell(isPresented: true, size: .sm, contained: true) {
                RegionBlock(label: "Header", tint: MuiTokens.surfaceAlt).frame(height: 24)
            } content: {
                RegionBlock(label: "Body", tint: MuiTokens.imageCanvas).frame(height: 50)
            } footer: {
                RegionBlock(label: "Footer", tint: MuiTokens.surfaceAlt).frame(height: 24)
            }
            .frame(height: 180)
        }
    }

}

/// A labeled placeholder block standing in for a Template region — §5's
/// "Regions only. No content." means these cards have nothing real to
/// project into each slot, so a tinted rectangle with its region name is
/// the specimen itself.
private struct RegionBlock: View {
    let label: String
    let tint: Color

    var body: some View {
        Rectangle()
            .fill(tint)
            .overlay(
                Text(label)
                    .font(MuiTokens.TypeScale.font(.toolLabel))
                    .foregroundStyle(MuiTokens.textMuted)
            )
    }
}

#Preview {
    ScrollView {
        TemplatesGallerySection().padding()
    }
    .background(MuiTokens.bg)
}
