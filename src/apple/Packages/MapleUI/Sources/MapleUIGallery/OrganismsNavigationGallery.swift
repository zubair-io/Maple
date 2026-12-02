// OrganismsNavigationGallery.swift — Organisms §4.2 (Navigation): Tool
// Dock. See OrganismsGallerySection.swift for the tab this feeds into.

import SwiftUI

struct OrganismsNavigationGallery: View {
    var body: some View {
        VStack(alignment: .leading, spacing: MuiTokens.spacingMd) {
            toolDockCard
        }
    }

    private var toolDockCard: some View {
        GallerySpecimenCard(name: "Tool Dock", purpose: "Tool group switcher", builtFrom: "Action Button, Divider, Icon") {
            HStack(spacing: MuiTokens.spacingLg) {
                ToolDockDemo(horizontal: false)
                ToolDockDemo(horizontal: true)
            }
        }
    }

}

private struct ToolDockDemo: View {
    let horizontal: Bool
    @State private var active = "crop"
    private static let symbols = ["crop": "crop", "adjust": "slider.horizontal.3", "heal": "bandage"]
    var body: some View {
        MuiToolDock(
            entries: [.item(item("crop", "Crop")), .item(item("adjust", "Adjust")), .divider, .item(item("heal", "Heal"))],
            horizontal: horizontal, onSelect: { active = $0 }
        ) { item in
            MuiToolDockSymbol(name: Self.symbols[item.id] ?? "circle")
        }
    }

    private func item(_ id: String, _ label: String) -> MuiToolDockItem {
        MuiToolDockItem(id: id, label: label, isSelected: id == active, isModified: id == "adjust", identifier: "gallery-dock-\(id)")
    }
}

