// OrganismsPanelsGalleryB.swift — Organisms §4.3 (Inspectors & panels),
// second half: Film Panel, Presets Panel, Scopes Panel. See OrganismsGallerySection.swift
// for the tab this feeds into, and OrganismsPanelsGalleryA.swift for the
// first seven.

import SwiftUI

struct OrganismsPanelsGalleryB: View {
    var body: some View {
        VStack(alignment: .leading, spacing: MuiTokens.spacingMd) {
            filmPanelCard
            presetsPanelCard
            scopesPanelCard
        }
    }

    private var filmPanelCard: some View {
        GallerySpecimenCard(name: "Film Panel", purpose: "Look catalog with strength", builtFrom: "Icon, Living Slider") {
            HStack(alignment: .top, spacing: MuiTokens.spacingSm) {
                FilmPanelDemo(compact: false)
                FilmPanelDemo(compact: true)
            }
        }
    }

    private var presetsPanelCard: some View {
        GallerySpecimenCard(name: "Presets Panel", purpose: "Save, apply, delete presets", builtFrom: "List Row, Button, Dialog") {
            HStack(alignment: .top, spacing: MuiTokens.spacingSm) {
                PresetsPanelDemo()
                statesColumn(
                    loading: { PresetsPanelDemo(saved: [], isLoading: true) },
                    empty: { PresetsPanelDemo(saved: []) }
                )
            }
        }
    }

    private var scopesPanelCard: some View {
        GallerySpecimenCard(name: "Scopes Panel", purpose: "Pinned four-up scope stack", builtFrom: "Histogram, Waveform, Parade, Vectorscope") {
            ScopesPanelDemo()
        }
    }

    private func statesColumn(loading: @escaping () -> some View, empty: @escaping () -> some View) -> some View {
        VStack(alignment: .leading, spacing: MuiTokens.spacingXs) {
            labeled("Loading", loading())
            labeled("Empty", empty())
        }
    }

    private func labeled(_ label: String, _ content: some View) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            MuiText(label, variant: .toolLabel, color: .muted)
            content
                .frame(width: 160, height: 76)
                .background(MuiTokens.imageCanvas, in: RoundedRectangle(cornerRadius: MuiTokens.radiusSm, style: .continuous))
        }
    }
}

private struct FilmPanelDemo: View {
    let compact: Bool
    @State private var strength = 80.0
    @State private var category = "film"
    @State private var selected: String? = "kodak"
    var body: some View {
        MuiFilmPanel(
            categories: [MuiFilmCategory(id: "film", label: "Film"), MuiFilmCategory(id: "slide", label: "Slide")],
            selectedCategoryId: category,
            looks: [MuiFilmLook(id: "kodak", name: "Kodak Gold"), MuiFilmLook(id: "portra", name: "Portra 400")],
            selectedLookId: selected, compact: compact,
            onSelectCategory: { category = $0 }, onSelectLook: { selected = $0 }
        ) {
            MuiLivingSlider(label: "Strength", value: $strength, range: 0...100)
        }
        .frame(width: 240)
    }
}

private struct PresetsPanelDemo: View {
    var saved = [
        MuiPresetItem(id: "1", name: "Moody Landscape", summary: "4 settings"),
        MuiPresetItem(id: "2", name: "Portrait Warm", summary: "2 settings"),
    ]
    var isLoading = false
    @State private var name = ""
    var body: some View {
        MuiPresetsPanel(
            builtIn: [MuiPresetItem(id: "flat", name: "Flat", summary: "1 setting")],
            saved: saved, isLoading: isLoading, draftName: $name, canSave: !name.isEmpty,
            saveHint: "Saves 2 edited settings.", onSave: {}, onApply: { _ in }, onDelete: { _ in }
        )
        .frame(width: 240, height: 300)
    }
}

private struct ScopesPanelDemo: View {
    var body: some View {
        MuiScopesPanel(sample: MuiScopeSample(
            histogram: MuiScopeHistogramSample(r: (0..<24).map { $0 * 3 }, g: (0..<24).map { $0 * 2 }, b: (0..<24).map { 48 - $0 }),
            waveformLuma: (0..<48).map { Double($0) / 48 },
            parade: MuiScopeParadeSample(r: (0..<24).map { Double($0) / 24 }, g: (0..<24).map { Double($0) / 24 * 0.8 }, b: (0..<24).map { Double($0) / 24 * 0.6 }),
            vectorscope: (0..<30).map { i in MuiVectorscopeSample(r: Double(i % 5) / 5, g: Double(i % 3) / 3, b: Double(i % 7) / 7) }
        ))
        .frame(width: 220)
    }
}

