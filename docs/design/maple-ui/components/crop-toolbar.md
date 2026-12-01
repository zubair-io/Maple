# Crop Toolbar

**Tier:** Organism

## Purpose

The controls of the crop tool: a row of aspect-ratio presets, a straighten slider with its angle
readout, and Reset and Done. The crop rectangle itself is the [Crop Overlay](crop-overlay.md)
over the canvas; the toolbar is the strip of values beside it, and it takes the place of the
ruler while the Crop tool is selected.

On Apple there is one toolbar, `MuiCropToolbar` (`OrganismsB/MuiCropToolbar.swift`). The editor
draws it through `EditorCropControls`, a binding in MapleEditorUI that connects the presets, the
angle, Reset and Done to the edit, one undo step per action. The web has `lib/ui/crop-toolbar/`
and Windows has `MuiCropToolbar.cs`.

Apple's toolbar is the editor's own since it became the shared one, and differs from Web's. The
differences are listed below, and #6310 tracks bringing Web to match.

## Variants

There is one variant: two rows, the presets above and the straighten slider with Reset and Done
below, filling the width it is given. The preset row scrolls sideways when the presets do not
fit.

Web's toolbar is one wrapping row: a chip row of presets, a straighten drag bar and a Reset
button. It has no Done button.

## States

- **Preset selected:** the selected chip has a `primary` label in semibold, a `primary` fill at
  15% and a `primary` outline. The others have a `text-main` label on `surface-alt` with a
  `border` outline. Exactly one preset is selected.
- **Straightening:** the slider moves the angle within its range, ±45° by default, and the
  readout follows to one decimal ("7.5°"). The toolbar tells its host when a straighten drag
  ends, so the host can close its undo step.
- **Reset enabled / disabled:** the host says whether there is anything to reset. A disabled
  Reset is drawn in `text-muted` and takes no input.
- **Done:** always enabled. The host decides what leaving the crop tool means.

## Tokens used

- Background: `bg`
- Chip: `surface-alt` fill, `border` outline, `text-main` label, `radius-sm` corners; selected:
  `primary` label and outline, `primary` at 15% fill
- Angle icon and readout: `text-muted`. Reset: `text-main`, or `text-muted` when disabled. Done:
  `primary`
- Spacing between the two rows and inside the slider row: `spacing-sm`. Padding across:
  `spacing-md`

Values with no matching token, kept as they were in the editor:

| Property                                                | Value                             | Nearest token              | Token value            |
| ------------------------------------------------------- | --------------------------------- | -------------------------- | ---------------------- |
| Chip gap, chip padding up and down, padding up and down | 6 pt                              | `spacing-xs`, `spacing-sm` | 4, 8                   |
| Chip padding across, gap between controls               | 12 pt                             | `spacing-sm`, `spacing-md` | 8, 16                  |
| Preset row inset                                        | 2 pt                              | `spacing-xs`               | 4                      |
| Chip label                                              | system 12 pt, regular or semibold | `chip-label`               | Lato Bold 11           |
| Angle readout                                           | system 11 pt medium               | `value-chip`               | system mono 11 regular |
| Reset and Done labels                                   | system 12 pt, medium and semibold | `body`                     | Lato 13                |
| Chip outline width                                      | 0.5 pt                            | none                       | —                      |

## Props

- Apple (`MuiCropToolbar`):
  - `presets`, each with an `id` and a `label`
  - `selectedPresetId`
  - `angle` (binding)
  - `angleRange`
  - `canReset`
  - `idPrefix`, which names the accessibility identifiers for this host
  - `onSelectPreset`, given the preset's `id`
  - `onStraightenEnded`
  - `onReset` and `onDone`
- Web (`mui-crop-toolbar`):
  - Inputs: `aspect` and `angle` (two-way), `aspectChips`, `resetDisabled`, `straightenTestId`,
    `resetTestId`
  - Outputs: `aspectChanged`, `angleChanged`, `resetRequested`, `straightenDragStart`,
    `straightenDragEnd`

On Apple the host owns the values: the toolbar reports a preset choice and a reset and changes
nothing itself. Web's toolbar sets its own aspect and angle back to their defaults on Reset.

## Accessibility

- The toolbar is one container, and the preset row is a container inside it.
- Each preset is a button labelled "Aspect" and its label, with the selected trait when chosen.
- The slider is labelled "Straighten" and valued with the angle readout.
- Reset is labelled "Reset crop" and Done "Done cropping".
- Identifiers are built from the host's `idPrefix`: `-toolbar`, `-aspect-row`, `-aspect-` and the
  preset's `id`, `-straighten`, `-reset` and `-done`. The editor's prefix is `editor-crop`, and
  UI tests find the controls by these.
