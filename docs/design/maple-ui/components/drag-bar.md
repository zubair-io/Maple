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

The web has `lib/ui/drag-bar/`, and Windows has `MuiDragBarMath` plus the WinUI smoke surface.
Apple's behaviour is ahead of both since the editor's ruler became the shared one. The
differences are listed below, and #6310 tracks bringing Web to match.

## Variants

- **Horizontal** (all platforms): the minimum is on the leading end and the maximum on the
  trailing end. The compact editor shows it under the photo for the selected tool.
- **Vertical** (Apple only, `MuiDragBar.Axis.vertical`, #5564): the same
  ruler turned on end, with the maximum at the top. It's the right-hand column of the landscape
  vertical control bar on iPad and the open Duo (`EditorVerticalControlBar`), next to the group
  tabs and the tool buttons. Web and Windows have no landscape vertical bar and no vertical ruler.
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
  - On Apple the value moves relative to where the drag started, so touching the ruler never
    makes the value jump. Horizontal drags track left and right; vertical drags go up for more and
    down for less. The value is continuous.
  - On the web the ruler jumps to the touch point by default and can move relative to the drag
    start instead (`dragMode`). It snaps the value to `step`.
- **Fine mode:** a long press scales the rest of the drag down. Apple waits 0.5 s and scales to
  0.25×, starting from the value already shown. Web takes both numbers as inputs.
- **Reset** (Apple): a double tap sets the value to `defaultValue`.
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
- Web: `border` ticks, a `primary` middle tick, a `text-main` marker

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
  - Inputs: `label`, `ariaLabel`, `min`, `max`, `step`, `disabled`, `testId`, `dragMode`
    (`absolute` | `relative`), `longPressMs` and `fineModeSensitivity`
  - Outputs: `dragStart`, `dragEnd`, `fineModeEngaged`, `crossedZero` and `reachedExtreme`

## Accessibility

- Apple:
  - It's one adjustable element in either orientation, labelled with `label` and valued with the
    formatted value.
  - Increment and decrement work as its adjustable action. It also has named actions: "Reset",
    which does the same as double-tap, and "Fine adjustment".
  - Keyboard (when focused): Left/Down decrease, Right/Up increase, and Home/End jump to the ends of
    the range. The vertical ruler keeps these keys, so Up raises the value, matching the drag
    direction.
- On the web, it's a `role="slider"` with arrow-key nudges.
- In the vertical bar, each group tab is a separate button labelled with the group name. The label
  is only turned on end when drawn, so VoiceOver reads it the usual way. The bar's Reset All button
  is labelled "Reset all adjustments".
