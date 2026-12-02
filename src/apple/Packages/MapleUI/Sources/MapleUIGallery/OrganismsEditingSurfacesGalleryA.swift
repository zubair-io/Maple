// OrganismsEditingSurfacesGalleryA.swift — Organisms §4.5 (Editing
// surfaces): Crop Toolbar. See OrganismsGallerySection.swift for the tab
// this feeds into.

import SwiftUI

struct OrganismsEditingSurfacesGalleryA: View {
    var body: some View {
        VStack(alignment: .leading, spacing: MuiTokens.spacingMd) {
            GallerySpecimenCard(name: "Crop Toolbar", purpose: "Aspect presets and straighten", builtFrom: "Icon, Text") { CropToolbarDemo() }
        }
    }
}

private struct CropToolbarDemo: View {
    @State private var aspect = "16:9"
    @State private var angle = 4.0
    var body: some View {
        MuiCropToolbar(
            presets: ["free", "1:1", "4:5", "16:9"].map { MuiCropToolbar.Preset(id: $0, label: $0) },
            selectedPresetId: aspect, angle: $angle, canReset: angle != 0,
            onSelectPreset: { aspect = $0 }, onReset: { angle = 0 }, onDone: {})
    }
}

