# Color Grading Panel

**Tier:** Organism

## Purpose

The control surface of the Color Grading tool: a [Color Wheel](color-wheel.md) for each tonal
zone (Shadows, Midtones, Highlights and Global), a luminance control under each, and the
controls that set how the zones meet. It takes the place of the slider stack while the tool is
selected.

On Apple there is one panel, `MuiColorGradingPanel` (`Organisms/MuiColorGradingPanel.swift`). It
draws the grid of zones with their titles and wheels, and its host supplies each zone's
luminance control and the controls under the grid. The editor draws it through
`EditorColorGrading`, a binding in MapleEditorUI that supplies the luminance, Balance and
Blending [Living Sliders](living-slider.md) and the tonal zone weights strip. That strip plots
how much each zone weighs across the tonal range from the grade's own zone edges, with a handle
on each edge; it reads the core's zone-edge geometry, so it stays in the editor module. The web
has `lib/ui/color-grading-panel/` and Windows has `MuiColorGradingPanel.cs`.

Apple's panel is the editor's own since it became the shared one, and differs from Web's. The
differences are listed below, and #6310 tracks bringing Web to match.

## Variants

- **Regular:** two columns of zones, 96 pt wheels, 14 pt between columns and rows of controls.
- **Compact** (a phone): 72 pt wheels and 10 pt spacing.

Web's panel is one row of three wheels (Shadows, Midtones, Highlights) with Blending and Balance
sliders it draws itself. It has no Global zone and no zone weights strip.

## States

- **Wheel dragged:** the wheel reports once before its first change and once when it ends, and
  the panel passes both on, so the host can make a drag one undo step.
- Everything else is the state of the wheels and of the host's controls.

## Tokens used

- Zone title: `text-muted`. The editor passes its own muted text colour, `#A8A097` against the
  token's `#a8a29e`.
- Padding up and down, and the padding around a wheel: `spacing-xs`. Space under a title and a
  wheel: `spacing-sm`, or `spacing-xs` when compact. Row spacing of the grid: `spacing-md`

Values with no matching token, kept as they were in the editor:

| Property                   | Value                         | Nearest token              | Token value  |
| -------------------------- | ----------------------------- | -------------------------- | ------------ |
| Column and control spacing | 14 pt, or 10 pt compact       | `spacing-sm`, `spacing-md` | 8, 16        |
| Zone title                 | system 9 pt semibold, tracked | `eyebrow`                  | Lato Bold 10 |
| Wheel                      | 96 pt, or 72 pt compact       | none                       | —            |

## Props

- Apple (`MuiColorGradingPanel`):
  - `zones`, each with an `id`, a `title` and bindings to its `hue` and `saturation`
  - `compact`
  - `titleColor`
  - `idPrefix`, which names the accessibility identifiers for this host
  - `onWheelCommit` and `onWheelEnd`
  - `luminance`, the host's control under a zone's wheel
  - `controls`, the host's controls under the grid
- Web (`mui-color-grading-panel`):
  - Two-way values for the three wheels, their luminances, `blending` and `balance`

## Accessibility

- The panel is one container, and each zone is a container inside it.
- Each wheel is labelled with its zone's title and "colour wheel".
- Identifiers are built from the host's `idPrefix`: `-panel`, and `-zone-` followed by the
  zone's title in lower case. The editor's prefix is `editor-color-grading`. The editor's strip
  and its two edge handles keep their own identifiers
  (`editor-color-grading-zone-weights`, `color-grade-shadow-edge-handle` and
  `color-grade-highlight-edge-handle`).
