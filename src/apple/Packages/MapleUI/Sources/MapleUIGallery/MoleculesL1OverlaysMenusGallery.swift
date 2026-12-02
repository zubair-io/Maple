// MoleculesL1OverlaysMenusGallery.swift — Molecules L1 tab, catalog §2.4
// Overlays & menus: Popover, Context Menu.
// Each specimen shows its trigger with the panel pinned open via a
// `.constant(true)` binding, so the gallery's static grid can display the
// panel content without needing per-card interaction state.

import SwiftUI

extension MoleculesL1GallerySection2 {
    var popoverCard: some View {
        GallerySpecimenCard(name: "Popover", purpose: "Anchored floating container", builtFrom: "(none — positioning primitive)") {
            MuiButton(label: "Trigger", variant: .secondary) {}
                .muiPopover(isPresented: true, placement: .bottom, closeRequested: {}) {
                    MuiText("Panel content", variant: .body, color: .muted)
                        .frame(width: 140)
                }
                .padding(.bottom, 56)
        }
    }

    var contextMenuCard: some View {
        GallerySpecimenCard(name: "Context Menu", purpose: "Keyboard-navigable action list", builtFrom: "Popover, Icon, Text, Divider") {
            MuiContextMenu(
                open: .constant(true),
                entries: [
                    .item(MuiContextMenuItem(id: "rename", label: "Rename", icon: "pencil")),
                    .divider,
                    .item(MuiContextMenuItem(id: "delete", label: "Delete", icon: "trash", destructive: true)),
                ],
                select: { _ in }
            ) {
                MuiButton(label: "Actions", variant: .secondary, trailingIcon: "chevron.down") {}
            }
            .padding(.bottom, 90)
        }
    }

}
