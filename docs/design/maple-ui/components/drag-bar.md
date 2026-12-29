# Drag Bar

**Tier:** Molecules-L1

## Purpose

A tick-marked ruler for scrubbing one value. The photo stays visible because the ruler is only a
strip of ticks and a marker.

On Apple the ruler is one view. `MuiDragBar` (`Molecules/MuiDragBar.swift`) is
[`MuiLivingSlider`](living-slider.md) in its ruler styles, so the ruler and the slider share one
drag, fine-mode, reset and keyboard contract. The editor reaches the same styles through
`EditorRuler`, a binding in MapleEditorUI that edits the selected tool's field, passes the
editor's palette and plays its haptics, so a whole drag is one undo step.

The web has `lib/ui/drag-bar/`, which shares its drag, fine-mode, reset and keyboard code with the
web living slider (`lib/ui/internal/scrub-gesture.ts`), and Windows has `MuiDragBarMath` plus the
WinUI smoke surface. Apple and Web behave the same; the places where they differ on purpose are
under Platform differences.

## Variants

- **Horizontal** (all platforms): the minimum is on the leading end and the maximum on the
  trailing end. The compact editor shows it under the photo for the selected tool.
- **Vertical** (Apple only, `MuiDragBar.Axis.vertical`, #5564): the same
  ruler turned on end, with the maximum at the top. It's the right-hand column of the landscape
  vertical control bar on iPad and the open Duo (`EditorVerticalControlBar`), next to the group
  tabs and the tool buttons. Web and Windows have no landscape vertical bar and no vertical ruler.
- **Tape** (Web, `look="tape"`; Apple, `MuiLivingSlider` with `style: .tape`): Transit's phone
  ruler. The scale is three rulers long and moves
  under a fixed red needle, with a taller tick at the default. Dragging left raises the value,
  because the finger pushes the scale. The needle turns `--transit-changed` in fine mode.
- **Gradient track:** for tools whose values follow a colour or tone gradient (Temperature, Tint,
  Exposure…), an 8 pt capsule filled with that gradient replaces the 1 pt baseline. The vertical
  ruler runs the gradient from bottom to top.

Both orientations draw the same geometry along their own axis. There are 21 ticks, and the 11th
(index 10) is always the emphasised middle tick, whatever the range. Ordinary ticks are 6 pt long
across the axis and the middle tick is 14 pt.

## States

- **Default:** the baseline or gradient capsule, the ticks, and the value marker at the current
  value.
- **Dragging:**
  - The value moves relative to where the drag started, so touching the ruler never makes the
    value jump. Horizontal drags track left and right; vertical drags go up for more and down
    for less. The value is continuous. The first 4 points are a tap's reach and do not count.
- **Fine mode:** a 0.5 s long press scales the rest of the drag to 0.25×, starting from the
  value already shown.
- **Reset:** a double tap or double click sets the value to `defaultValue`.
- **Disabled:** input is ignored, for example while a sidecar loads. Apple follows the
  surrounding view's enabled state.
- **Hidden (vertical bar):** tools without a single primary field (Crop, HSL, Color Grade, Tone
  Curve, Film, Geometry, Lens, Defringe, Mask, Heal) show their own panel instead of the ruler.

## Tokens used

- Apple:
  - Baseline and ordinary ticks: `border`
  - Middle tick and the gradient capsule's outline (at 50%): `border-hi`
  - 2 × 22 pt value marker: `primary`
  - `border` and `border-hi` belong to the slider's palette, which a host can replace. The editor
    passes `#322D26` and `#4A443B`; the table in [living-slider.md](living-slider.md) lists them
    against the tokens.
- Vertical bar surface (the editor's, not the ruler's): `ProTokens.bg` at `ProGlass.opacity`,
  18 pt corner radius, column dividers in `ProTokens.border`
- Web: the same tokens. `border` baseline and ticks, a `border-hi` middle tick, a `primary`
  marker

## Props

- Apple (`MuiDragBar`):
  - `label`, used as the accessibility label; the ruler draws no label row
  - `value` (binding)
  - `range`
  - `defaultValue`, the reset target
  - `gradient` (optional stops)
  - `axis`: `.horizontal` or `.vertical`
  - `palette`
  - `onFeedback`, `onCommit` and `onEditingChanged`, as on the living slider
- Web (`mui-drag-bar`):
  - Inputs: `label`, used as the accessible name; `ariaLabel`, a value-carrying name that
    replaces it; `value` (two-way), `min`, `max`, `defaultValue`, `gradient` (a CSS gradient),
    `displayValue`, a host-formatted readout spoken as the value; `resetBy`, `disabled`, `testId`,
    `look` (`scale` or `tape`)
  - Outputs: `dragStart`, `dragEnd`, `feedback`, `resetRequest`

## Accessibility

- Apple:
  - It's one adjustable element in either orientation, labelled with `label` and valued with the
    formatted value.
  - Increment and decrement work as its adjustable action. It also has named actions: "Reset",
    which does the same as double-tap, and "Fine adjustment".
  - Keyboard (when focused): Left/Down decrease, Right/Up increase, and Home/End jump to the ends of
    the range. The vertical ruler keeps these keys, so Up raises the value, matching the drag
    direction.
- On the web it's a `role="slider"` whose value text is the formatted value, with the same keys:
  the arrows nudge by the keyboard step of the range and Home/End jump to its ends.
- In the vertical bar, each group tab is a separate button labelled with the group name. The label
  is only turned on end when drawn, so VoiceOver reads it the usual way. The bar's Reset All button
  is labelled "Reset all adjustments".

## Platform differences

These are kept on purpose; they are not gaps to close.

- **Vertical ruler.** Apple only. It exists for the landscape vertical control bar on iPad and
  the open Duo, and Web has no such bar.
- **Who resets.** As on the [living slider](living-slider.md): Web's `resetBy="host"` leaves the
  reset to a host whose default is not a plain value on the ruler. The editor's ruler works in an
  internal ±100 space where a one-sided tool's default is not the middle.
- **Gradient.** Apple takes colour stops; Web takes a CSS gradient string.
- **Disabled.** Apple follows the surrounding view's enabled state; Web takes a `disabled` input.
- **Assistive actions.** Apple's named actions have no Web equivalent beyond the keyboard.
