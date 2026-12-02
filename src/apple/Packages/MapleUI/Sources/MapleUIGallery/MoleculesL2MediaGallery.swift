// MoleculesL2MediaGallery.swift — Molecules L2 tab, catalog §3 media/grid
// group: Card, Filmstrip Row, Filmstrip Rail.

import SwiftUI

extension MoleculesL2GallerySection {

    var cardCard: some View {
        GallerySpecimenCard(name: "Card", purpose: "Image + title + metadata tile", builtFrom: "Image, Text, Badge") {
            MuiCard(url: nil, alt: "Trip cover", title: "Iceland 2026", subtitle: "214 photos", badgeLabel: "New")
        }
    }

    var filmstripRowCard: some View {
        GallerySpecimenCard(name: "Filmstrip Row", purpose: "Horizontal scrolling thumbnails", builtFrom: "Filmstrip Tile") {
            MuiFilmstripRow(
                items: [
                    MuiFilmstripItem(id: "1", url: nil, alt: "Frame 1"),
                    MuiFilmstripItem(id: "2", url: nil, alt: "Frame 2"),
                    MuiFilmstripItem(id: "3", url: nil, alt: "Frame 3"),
                ],
                activeId: "2", label: \.alt, onSelect: { _ in }
            ) { item, isActive, shape in
                MuiFilmstripTile(item: item, isActive: isActive, shape: shape)
            }
        }
    }

    var filmstripRailCard: some View {
        GallerySpecimenCard(name: "Filmstrip Rail", purpose: "Collapsible vertical thumbnails", builtFrom: "Filmstrip Tile, Icon") {
            HStack(alignment: .top, spacing: MuiTokens.spacingMd) {
                MuiFilmstripRail(
                    items: [MuiFilmstripItem(id: "1", url: nil, alt: "Frame 1"), MuiFilmstripItem(id: "2", url: nil, alt: "Frame 2")],
                    activeId: "1", label: \.alt, onSelect: { _ in }
                ) { _, isActive, shape in
                    MuiFilmstripTile(image: nil, isActive: isActive, shape: shape)
                }
            }
        }
    }
}
