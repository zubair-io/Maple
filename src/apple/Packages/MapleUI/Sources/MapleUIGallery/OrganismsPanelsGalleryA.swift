// OrganismsPanelsGalleryA.swift — Organisms §4.3 (Inspectors & panels),
// first half: Color Grading Panel, HSL Panel. See
// OrganismsGallerySection.swift for the tab this feeds into, and
// OrganismsPanelsGalleryB.swift for the rest.

import SwiftUI

struct OrganismsPanelsGalleryA: View {
    var body: some View {
        VStack(alignment: .leading, spacing: MuiTokens.spacingMd) {
            colorGradingPanelCard
            hslPanelCard
        }
    }

    private var colorGradingPanelCard: some View {
        GallerySpecimenCard(name: "Color Grading Panel", purpose: "Shadows / mids / highlights", builtFrom: "Color Wheel, Living Slider") {
            ColorGradingPanelDemo()
        }
    }

    private var hslPanelCard: some View {
        GallerySpecimenCard(name: "HSL Panel", purpose: "Per-band hue / sat / luminance", builtFrom: "Living Slider") {
            HslPanelDemo()
        }
    }
}

private struct ColorGradingPanelDemo: View {
    @State private var hues = [210.0, 0, 40, 0]
    @State private var saturations = [20.0, 0, 30, 0]
    @State private var luminances = [0.0, 0, 0, 0]
    @State private var balance = 0.0
    private static let titles = ["Shadows", "Midtones", "Highlights", "Global"]
    var body: some View {
        MuiColorGradingPanel(
            zones: Self.titles.indices.map {
                MuiColorGradingZone(id: "\($0)", title: Self.titles[$0], hue: $hues[$0], saturation: $saturations[$0])
            },
            compact: true,
            luminance: { zone in
                MuiLivingSlider(label: "Lum", value: $luminances[Int(zone.id) ?? 0], range: -100...100, isBipolar: true)
            },
            controls: {
                MuiLivingSlider(label: "Balance", value: $balance, range: -100...100, isBipolar: true)
            }
        )
        .frame(width: 280)
    }
}

private struct HslPanelDemo: View {
    @State private var active = "red"
    @State private var hue = 10.0
    @State private var saturation = -5.0
    @State private var luminance = 0.0
    private static let bands: [(id: String, swatch: Color)] = [
        ("red", .red), ("orange", .orange), ("yellow", .yellow), ("green", .green),
        ("aqua", .cyan), ("blue", .blue), ("purple", .purple), ("magenta", .pink),
    ]
    var body: some View {
        MuiHslPanel(
            bands: Self.bands.map { MuiHslPanelBand(id: $0.id, label: $0.id.capitalized, swatch: $0.swatch, isModified: $0.id == "red") },
            selectedBandId: active, onSelectBand: { active = $0 }
        ) {
            MuiLivingSlider(label: "Hue", value: $hue, range: -100...100, isBipolar: true)
            MuiLivingSlider(label: "Saturation", value: $saturation, range: -100...100, isBipolar: true)
            MuiLivingSlider(label: "Luminance", value: $luminance, range: -100...100, isBipolar: true)
        }
        .frame(width: 260)
    }
}
