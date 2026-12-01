# HSL Panel

**Tier:** Organism

## Purpose

The control surface of the HSL colour mixer: pick one of eight hue bands, then shift that band's
hue, saturation and luminance. It takes the place of the slider stack while the HSL tool is
selected, because the tool has 24 fields and no single main one.

On Apple there is one panel, `MuiHslPanel` (`Organisms/MuiHslPanel.swift`). It draws the mode
switch and the row of band swatches, and its host supplies the controls below them. The editor
draws it through `EditorHslMixer`, a binding in MapleEditorUI that lists the bands in the
pipeline's order, supplies three [Living Sliders](living-slider.md) for the selected band, and
swaps in the color curves surface for the other mode. The web has `lib/ui/hsl-panel/` and
Windows has `MuiHslPanel.cs`.

Apple's panel is the editor's own since it became the shared one, and differs from Web's. The
differences are listed below, and #6310 tracks bringing Web to match.

## Variants

- **With a mode switch:** two or more equal-width chips above the bands. The editor has "8-Band
  Mixer" and "Color Curves". A host with one mode passes none and the row is left out.
- **With bands:** a row of 18 pt round swatches, with the selected band's name in capitals at
  the trailing end. A mode that has no bands passes none and the row is left out.

Web's panel is a chip row of band names over three sliders, with no mode switch.

## States

- **Mode selected:** a `primary` label in semibold, a `primary` fill at 15% and a `primary`
  outline. Other modes have a `text-muted` label and a `border` outline.
- **Mode modified:** a 4 pt `primary` dot after the label, when the host says anything in that
  mode is off its default.
- **Band selected:** a 2 pt `primary` ring around its swatch. Other swatches have a hairline
  `border` outline.
- **Band modified:** a 3 pt `primary` dot under the swatch, when the host says any of the band's
  fields is off its default.

## Tokens used

- Selected and modified marks: `primary`
- Unselected mode label, selected band name: `text-muted`. Outlines: `border`
- Mode chip corners: `radius-sm`. Space between the rows: `spacing-sm`. Space between mode
  chips and their vertical padding: `spacing-xs`

Every colour is a generated token, so the panel has no palette. The band swatches are the
host's. Values with no matching token, kept as they were in the editor:

| Property                  | Value                         | Nearest token              | Token value  |
| ------------------------- | ----------------------------- | -------------------------- | ------------ |
| Gap between band swatches | 6 pt                          | `spacing-xs`, `spacing-sm` | 4, 8         |
| Mode label                | system 10 pt                  | `tool-label`               | Lato 10      |
| Band name                 | system 9 pt semibold, tracked | `eyebrow`                  | Lato Bold 10 |
| Swatch, dots              | 18, 4 and 3 pt                | none                       | —            |

## Props

- Apple (`MuiHslPanel`):
  - `modes`, each with an `id`, a `label`, `isSelected`, `isModified` and an accessibility
    `identifier`
  - `bands`, each with an `id`, a `label`, a `swatch` colour and `isModified`
  - `selectedBandId`
  - `idPrefix`, which names the accessibility identifiers for this host
  - `onSelectMode` and `onSelectBand`, given the `id`
  - `controls`, the host's controls for the selected band or mode
- Web (`mui-hsl-panel`):
  - Inputs: `bands`, `values`, `activeBandId` (two-way)
  - Outputs: `valueChanged`

On Apple the host owns the selection and the values: the panel reports a tap and draws what it
is given. Web's panel sets its own active band and draws its own three sliders.

## Accessibility

- The panel is one container.
- Each mode chip and each band swatch is a button labelled with its name, with the selected
  trait when selected.
- Identifiers are built from the host's `idPrefix`: `-section`, `-bands`, and `-band-` followed
  by the band's `id`. Mode chips carry the identifier their host gives them. The editor's prefix
  is `editor-hsl`, and UI tests find the controls by these.
