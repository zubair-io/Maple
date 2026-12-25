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

Apple's toolbar is the editor's own since it became the shared one. Web's follows it; what still
differs is listed under Platform differences.

## Variants

There is one variant: two rows, the presets above and the straighten slider with Reset and Done
below, filling the width it is given. The preset row scrolls sideways when the presets do not
fit.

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
  - `background`, the page colour by default; clear when the host draws its own plate
  - `usesLineSlider`, off by default; draws the straighten slider as Transit's line on its own row
  - `onSelectPreset`, given the preset's `id`
  - `onStraightenEnded`
  - `onReset` and `onDone`
- Web (`mui-crop-toolbar`):
  - Inputs: `presets`, each with an `id`, a `label` and an optional `disabled`;
    `selectedPresetId`; `angle` (two-way); `angleMin` and `angleMax`; `canReset`; `idPrefix`
  - Outputs: `presetSelected`, given the preset's `id`; `straightenStarted`; `straightenEnded`;
    `resetRequested`; `doneRequested`

The host owns the values: the toolbar reports a preset choice, a reset and Done, and changes
nothing itself.

## Accessibility

- The toolbar is one container, and the preset row is a container inside it.
- Each preset is a button labelled "Aspect" and its label, with the selected trait when chosen.
- The slider is labelled "Straighten" and valued with the angle readout.
- Reset is labelled "Reset crop" and Done "Done cropping".
- Identifiers are built from the host's `idPrefix`: `-toolbar`, `-aspect-row`, `-aspect-` and the
  preset's `id`, `-straighten`, `-reset` and `-done`. The Apple editor's prefix is `editor-crop`
  and the Web editor's is `crop`; UI tests find the controls by these.

## Platform differences

These are kept on purpose; they are not gaps to close.

- **Straighten control.** Apple uses the system slider. Web has no system slider with a fine
  mode, so it uses the [Drag Bar](drag-bar.md): the drag is relative to where it starts, a hold
  slows it, and a double click returns the angle to 0°. The icon, the readout and the range are
  the same.
- **Start of a straighten edit.** Web also reports `straightenStarted`. The Web editor opens its
  undo step before the first change of a drag; Apple's closes one after the last.
- **Disabled preset.** A Web preset can be disabled. The Web editor disables the fixed ratios
  until it knows the image's size, since there is nothing to snap them to; Apple's editor always
  knows it.
- **Fonts.** Web uses its own sans face at the sizes above where Apple uses the system font.
- **Desktop layout.** The desktop editor (GPUI, `src/desktop`) shows the toolbar in its 320 pt
  side panel. The presets wrap onto a second row instead of scrolling sideways. The straighten
  slider has a row of its own, so its track is as long as the other sliders' tracks, and Reset
  and Done sit on a separate row below it. Unlike Web, there is no double-click reset; Apple has
  none either.
