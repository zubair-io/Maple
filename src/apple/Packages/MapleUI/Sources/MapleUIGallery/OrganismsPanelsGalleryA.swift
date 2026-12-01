// OrganismsPanelsGalleryA.swift — Organisms §4.3 (Inspectors & panels),
// first half: Inspector Panel, Info Panel, Enrichment Panel, Adjustments
// Panel, Color Grading Panel, HSL Panel. See
// OrganismsGallerySection.swift for the tab this feeds into, and
// OrganismsPanelsGalleryB.swift for the remaining six.

import SwiftUI

struct OrganismsPanelsGalleryA: View {
    var body: some View {
        VStack(alignment: .leading, spacing: MuiTokens.spacingMd) {
            inspectorPanelCard
            infoPanelCard
            enrichmentPanelCard
            adjustmentsPanelCard
            colorGradingPanelCard
            hslPanelCard
        }
    }

    private var inspectorPanelCard: some View {
        GallerySpecimenCard(name: "Inspector Panel", purpose: "Tabbed right-side detail region", builtFrom: "Tabs, Page Header") {
            InspectorPanelDemo()
        }
    }

    private var infoPanelCard: some View {
        GallerySpecimenCard(name: "Info Panel", purpose: "Full asset metadata", builtFrom: "Label-Value Grid, Histogram, Keyword Row, Rating & Flags, Inline Rename Field") {
            HStack(alignment: .top, spacing: MuiTokens.spacingSm) {
                InfoPanelDemo()
                VStack(alignment: .leading, spacing: 2) {
                    MuiText("Loading", variant: .toolLabel, color: .muted)
                    MuiInfoPanel(loading: true, filename: .constant(""), metadata: [], keywords: [])
                        .frame(width: 160, height: 220)
                        .background(MuiTokens.imageCanvas, in: RoundedRectangle(cornerRadius: MuiTokens.radiusSm, style: .continuous))
                }
            }
        }
    }

    private var enrichmentPanelCard: some View {
        GallerySpecimenCard(name: "Enrichment Panel", purpose: "AI-derived fields with live status", builtFrom: "Description Field, Faces Row, Place Row, Transcript Block, Vision Row, Badge") {
            EnrichmentPanelDemo()
        }
    }

    private var adjustmentsPanelCard: some View {
        GallerySpecimenCard(name: "Adjustments Panel", purpose: "All tool-group sliders", builtFrom: "Living Slider, Collapsible, Tabs") {
            AdjustmentsPanelDemo()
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

private struct InspectorPanelDemo: View {
    @State private var activeTab = "info"
    var body: some View {
        MuiInspectorPanel(
            title: "IMG_0042.dng",
            tabs: [MuiTab(id: "info", label: "Info"), MuiTab(id: "edit", label: "Edit")],
            activeTabId: $activeTab
        ) {
            MuiText(activeTab == "info" ? "Info body." : "Edit body.", variant: .body, color: .muted).padding(MuiTokens.spacingMd)
        }
        .frame(width: 240, height: 160)
    }
}

private struct InfoPanelDemo: View {
    @State private var filename = "IMG_0042.dng"
    @State private var rating = 4
    @State private var flag: MuiRatingFlagState = .pick
    var body: some View {
        MuiInfoPanel(
            filename: $filename,
            metadata: [MuiLabelValueRow(label: "Camera", value: "Sony A7 IV"), MuiLabelValueRow(label: "ISO", value: "400")],
            histogram: MuiInfoPanelHistogram(r: (0..<24).map { $0 * 3 }, g: (0..<24).map { $0 * 2 }, b: (0..<24).map { 48 - $0 }),
            keywords: [MuiChip(id: "1", label: "Sunset")],
            rating: $rating,
            flag: $flag
        )
        .frame(width: 220, height: 280)
    }
}

private struct EnrichmentPanelDemo: View {
    @State private var description = "A lone hiker crosses a black-sand beach at dusk."
    @State private var place = "Reynisfjara, Iceland"
    @State private var selectedPerson: String?
    var body: some View {
        MuiEnrichmentPanel(
            description: $description,
            descriptionStatus: .done,
            people: [MuiChip(id: "1", label: "Alex")],
            place: $place,
            placeOverridden: true,
            visionLabels: [MuiChip(id: "1", label: "Beach")],
            selectedPersonId: $selectedPerson
        )
        .frame(width: 260, height: 340)
    }
}

private struct AdjustmentsPanelDemo: View {
    @State private var activeTab = "basic"
    @State private var values: [String: Double] = ["exposure": 0.3, "contrast": 12, "temp": 5500]
    var body: some View {
        MuiAdjustmentsPanel(
            tabs: [MuiAdjustmentTab(id: "basic", label: "Basic", groups: [MuiAdjustmentsPanel.lightGroup, MuiAdjustmentsPanel.colorGroup])],
            values: values,
            activeTabId: $activeTab,
            valueChanged: { id, value in values[id] = value }
        )
        .frame(width: 260, height: 340)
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
