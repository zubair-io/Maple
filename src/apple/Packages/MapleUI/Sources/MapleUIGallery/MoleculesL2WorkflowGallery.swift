// MoleculesL2WorkflowGallery.swift — Molecules L2 tab, catalog §3
// workflow group: Progress Step.

import SwiftUI

extension MoleculesL2GallerySection {

    var progressStepCard: some View {
        GallerySpecimenCard(name: "Progress Step", purpose: "One step of a wizard", builtFrom: "Text, Progress, Button") {
            VStack(alignment: .leading, spacing: MuiTokens.spacingMd) {
                MuiProgressStep(index: 1, label: "Select photos", status: .done)
                MuiProgressStep(index: 2, label: "Choose destination", status: .active)
                MuiProgressStep(index: 3, label: "Confirm", status: .pending)
            }
        }
    }

}
