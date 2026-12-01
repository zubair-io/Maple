// MoleculesL1FormGallery.swift — Molecules L1 tab, catalog §2.1 Form &
// entry: Form Field, Inline Rename Field, Search Bar, Slider, Living
// Slider, Drag Bar, Color Wheel, 2-D Pad.

import SwiftUI

extension MoleculesL1GallerySection {
    var formFieldCard: some View {
        GallerySpecimenCard(name: "Form Field", purpose: "Label + control + help/error", builtFrom: "Text, Input, Text") {
            VStack(spacing: MuiTokens.spacingSm) {
                MuiFormField(label: "Display name", value: .constant("Ada Lovelace"), help: "Shown on shared albums")
                MuiFormField(label: "Email", value: .constant("not-an-email"), error: "Enter a valid email address")
            }
        }
    }

    var inlineRenameFieldCard: some View {
        GallerySpecimenCard(name: "Inline Rename Field", purpose: "Edit-mode filename field", builtFrom: "(none — primitive field)") {
            VStack(alignment: .leading, spacing: MuiTokens.spacingSm) {
                MuiInlineRenameField(
                    filename: "IMG_0042.dng", autofocus: false, onCommit: { _ in }, onCancel: {})
                MuiInlineRenameField(
                    filename: "IMG_0042.dng", errorText: "A file with that name already exists.",
                    autofocus: false, onCommit: { _ in }, onCancel: {})
            }
        }
    }

    var searchBarCard: some View {
        GallerySpecimenCard(name: "Search Bar", purpose: "Query pill with clear", builtFrom: "Icon, Input, Button") {
            VStack(spacing: MuiTokens.spacingSm) {
                MuiSearchBar(value: .constant(""), placeholder: "Search photos…")
                MuiSearchBar(value: .constant("sunset"), actionLabel: "Filters", actionIcon: "line.3.horizontal.decrease")
            }
        }
    }

    var sliderCard: some View {
        GallerySpecimenCard(name: "Slider", purpose: "Labeled slider with numeric readout", builtFrom: "Text, Input") {
            VStack(spacing: MuiTokens.spacingSm) {
                MuiSlider(label: "Exposure", value: .constant(0.3), range: -2...2, step: 0.1, unit: "EV")
                MuiSlider(
                    label: "Boundary Warp", value: .constant(50), unit: "%",
                    helper: "Stretches the edges toward a full rectangle.")
                MuiSlider(
                    label: "Boundary Warp", value: .constant(100), unit: "%",
                    helper: "Limited to 62% so the image doesn't fold.", helperTone: .warning)
                MuiSlider(label: "Locked", value: .constant(50), unit: "%", disabled: true)
            }
        }
    }

    var livingSliderCard: some View {
        GallerySpecimenCard(name: "Living Slider", purpose: "Gradient-track slider", builtFrom: "Text, Input") {
            MuiLivingSlider(
                label: "Temp",
                value: .constant(6500),
                range: 2000...12000,
                defaultValue: 6500,
                gradient: MuiLivingSlider.evenStops([.blue, .white, .orange]),
                displayValue: "6500 K"
            )
        }
    }

    var dragBarCard: some View {
        GallerySpecimenCard(name: "Drag Bar", purpose: "Tick-marked scrub control", builtFrom: "Text") {
            VStack(spacing: MuiTokens.spacingSm) {
                MuiDragBar(label: "Straighten", value: .constant(0), range: -45...45)
                MuiDragBar(
                    label: "Exposure", value: .constant(35),
                    gradient: MuiLivingSlider.evenStops([.black, .white]))
            }
        }
    }

    var colorWheelCard: some View {
        GallerySpecimenCard(name: "Color Wheel", purpose: "Draggable hue/saturation puck", builtFrom: "(none — primitive plot)") {
            MuiColorWheel(label: "Color wheel", hue: .constant(210), saturation: .constant(40))
                .frame(width: 96, height: 96)
        }
    }

    var pad2DCard: some View {
        GallerySpecimenCard(name: "2-D Pad", purpose: "Two-axis draggable puck", builtFrom: "(none — primitive plot)") {
            MuiPad2D(value: .constant(MuiPad2DValue(x: 0.2, y: -0.3)))
        }
    }
}
