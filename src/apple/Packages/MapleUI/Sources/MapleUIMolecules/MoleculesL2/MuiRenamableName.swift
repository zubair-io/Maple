// MuiRenamableName.swift — Maple UI Molecules-L2. The static-label chrome
// MuiMediaCell and MuiInfoPanel put around `MuiInlineRenameField`: the name
// as text until tapped, then the edit-mode field.

import MapleUIAtoms
import SwiftUI

package struct MuiRenamableName: View {
    @Binding var name: String
    let renamed: ((String) -> Void)?

    @State private var renaming = false

    package init(name: Binding<String>, renamed: ((String) -> Void)? = nil) {
        self._name = name
        self.renamed = renamed
    }

    package var body: some View {
        if renaming {
            MuiInlineRenameField(
                filename: name,
                onCommit: { proposed in
                    name = proposed
                    renamed?(proposed)
                    renaming = false
                },
                onCancel: { renaming = false }
            )
        } else {
            Button {
                renaming = true
            } label: {
                MuiText(name, variant: .rowLabel, truncate: true)
                    .frame(minHeight: 44, alignment: .leading)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Rename \(name)")
        }
    }
}
