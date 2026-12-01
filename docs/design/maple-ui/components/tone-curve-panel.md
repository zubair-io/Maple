# Tone Curve Panel

**Tier:** Organism

## Purpose

The control surface of the Tone Curve tool: a square plot on which the photographer shapes a
point curve for one channel, and under it the four parametric regions (Highlights, Lights, Darks,
Shadows) with the split points between them. It takes the place of the slider stack while the
tool is selected, because the tool has eight fields and no single main one.

On Apple this is an editor component, not a design-system one. `ToneCurveSection`
(`MapleEditorUI/ToneCurveSection.swift`, with `ToneCurvePlot`, `ToneCurveSplitBar` and the knot
views) is the only tone curve panel. Its plot draws the curve through the port of the core's
curve evaluator, the same one the render uses, and adds, moves and removes points through the
core's curve operations. Maple UI does not depend on the core, and a second evaluator there would
let the drawn curve disagree with the rendered one, so Maple UI has no tone curve panel.

The web is different. It has two: the editor's `components/develop/tone-curve.component.ts`, and
a design-system `mui-tone-curve-panel` (a curve plot with its own drawing, plus four sliders)
that only the gallery uses. #6310 tracks that. Windows has `MuiToneCurvePanel` in its design
system.

## Variants

- **Scene** and **Display** families. Scene curves apply before the view transform, in
  scene-linear light. Display curves apply after it, per channel. Both can be set on one photo;
  the selector only chooses which family the plot edits. The parametric regions, the split bar
  and the mode row belong to the Scene family and are hidden for Display.
- **Channels:** Luma (called Master in the Display family), R, G and B.
- **Mode** (Scene family): per channel, or ratio preserving.
- On a phone the rows sit 6 pt apart, and 10 pt elsewhere.

## States

- **Identity curve:** a straight diagonal with its two end points. The curve is stored as an
  empty list, so an untouched curve leaves the sidecar clean.
- **Point added:** a press on the curve away from a point inserts one there.
- **Point dragged:** the point follows the pointer, held between its neighbours.
- **Point selected:** a readout shows its input and output, with a delete button. The two end
  points cannot be deleted.
- **Channel modified:** a small dot in the channel's colour under its chip.
- **Region active:** while a region slider or a split handle is dragged, the plot shades that
  region's range.
- **Reset curve:** returns the selected channel to identity. It is disabled when the channel is
  already identity.
- A whole drag, a mode change and a reset are each one undo step.

## Tokens used

The panel uses the editor's palette (`ProTokens`), not the generated tokens: the accent for the
Luma curve and selected chips, `curveRed` `#D1584A`, `curveGreen` `#5AA361` and `curveBlue`
`#4F7FC4` for the colour channels, and the editor's text and border colours. Its chips use the
generated `radius-sm`. The region sliders are [Living Sliders](living-slider.md).

## Props

- Apple (`ToneCurveSection`):
  - `state`, the editor state. The panel reads and writes the eight point curves, the four
    region amounts, the three split points and the curve mode on the edit.
- Web design system (`mui-tone-curve-panel`): points per channel, four region values and the
  active channel, each two-way.

## Accessibility

- The panel is one container (`editor-tone-curve-section`).
- Each family, mode and channel chip is a button with the selected trait; a channel chip is
  labelled with its name and "tone curve".
- Each curve point is an adjustable element with the hint "Arrow keys move the curve point. Tab
  moves to the next control." On iPad a hardware keyboard moves the selected point with the arrow
  keys.
- The delete button is labelled "Delete selected curve point", and Reset is labelled with the
  channel's name.
- Each split handle is labelled and valued as a percentage.
- Identifiers start with `editor-tone-curve-`: `family-`, `mode-`, `channel-`, `plot`, `knot-`
  and the point's index, `knot-readout`, `delete-knot`, `split-`, `reset-splits`, `reset`, and
  the region's name for each region slider. UI tests find the controls by these.
