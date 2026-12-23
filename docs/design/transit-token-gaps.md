# Transit token gaps

Facts for deciding the Transit values on Apple. Nothing here is a recommendation. The Transit design system itself is described in [transit/README.md](transit/README.md).

The Apple app reads colour from three places today:

- **The generated tokens** (`MapleUITokens`, from `raw-core`'s `ui_tokens.rs`), which `MuiTokens` in Maple UI and `MapleTokens` in `MapleTheme` both wrap. The design system and the library views use these.
- **The Pro palette** (`ProTokens`, `ProGlass`, `ProMotion` in `MapleTheme/ProTokens.swift`), written by hand. The editor uses it.
- **Values stated in a view.** `tools/check_ui_tokens.py` counts the colours; this page lists the values that came up when the editor's views became shared components (#6309).

A fourth set exists and no view reads it yet: the generated **Transit tokens** (`TransitTokens`, from `raw-core`'s `transit_tokens.rs`). Its values are listed in the last section.

"Nearest" for a colour means the smallest straight-line distance between the two colours' sRGB values, 0 to 441. For a size or a font it is the token a reader would reach for in that place.

## 1. Editor values that differ from the nearest generated token

Each row is a value a shared component now takes as a parameter (colours) or keeps as a constant (sizes), because no generated token has it. Where the editor's value equals a token, the component reads the token and there is no row: the editor's accent `#C4493A` equals `primary`, and its fonts for labels and readouts equal the generated type scale.

### Colours

| Component                 | Property                      | Editor value     | Nearest token | Token value |
| ------------------------- | ----------------------------- | ---------------- | ------------- | ----------- |
| Living slider, drag bar   | Track, ticks                  | `#322D26`        | `border`      | `#44403c`   |
| Living slider, drag bar   | Track highlight, middle tick  | `#4A443B`        | `border-hi`   | `#5a5552`   |
| Living slider             | Label                         | `#A8A097`        | `text-muted`  | `#a8a29e`   |
| Living slider             | Readout                       | `#6E675E`        | `text-muted`  | `#a8a29e`   |
| Filmstrip rail, tool dock | Panel                         | `#15130F` at 72% | `surface`     | `#262524`   |
| Filmstrip rail, tool dock | Tile placeholder, button fill | `#1D1B17`        | `surface-alt` | `#2e2c2a`   |
| Filmstrip rail, tool dock | Chevron, label                | `#A8A097`        | `text-muted`  | `#a8a29e`   |
| Tool dock                 | Outline and divider           | `#322D26`        | `border`      | `#44403c`   |
| Tool dock                 | Icon                          | `#F2EFE9`        | `text-main`   | `#e7e5e4`   |
| Colour grading panel      | Zone title                    | `#A8A097`        | `text-muted`  | `#a8a29e`   |
| Film panel                | Look text                     | `#F2EFE9`        | `text-main`   | `#e7e5e4`   |
| Film panel                | Category label                | `#A8A097`        | `text-muted`  | `#a8a29e`   |
| Film panel                | Outlines                      | `#322D26`        | `border`      | `#44403c`   |
| Film panel                | Card fill                     | `#1D1B17`        | `surface-alt` | `#2e2c2a`   |

These fourteen rows use seven distinct editor colours: `#15130F`, `#1D1B17`, `#322D26`, `#4A443B`, `#A8A097`, `#6E675E` and `#F2EFE9`. Each is a `ProTokens` value in section 2.

### Spacing, radii and type

| Component                   | Property                             | Editor value                | Nearest token              | Token value           |
| --------------------------- | ------------------------------------ | --------------------------- | -------------------------- | --------------------- |
| Inline rename field         | Row spacing                          | 6                           | `spacing-xs`, `spacing-sm` | 4, 8                  |
| Crop toolbar, HSL panel     | Chip gap, vertical padding           | 6                           | `spacing-xs`, `spacing-sm` | 4, 8                  |
| Crop toolbar, filmstrip row | Chip padding, control gap, end inset | 12                          | `spacing-sm`, `spacing-md` | 8, 16                 |
| Crop toolbar                | Preset row inset                     | 2                           | `spacing-xs`               | 4                     |
| Crop toolbar                | Chip, Reset and Done labels          | system 12 pt                | `chip-label`, `body`       | Lato Bold 11, Lato 13 |
| Crop toolbar                | Angle readout                        | system 11 pt medium         | `value-chip`               | system mono 11        |
| Filmstrip row               | Tile radius                          | 2                           | `radius-xs`                | 4                     |
| Tool dock                   | Label                                | system 9 pt                 | `tool-label`               | Lato 10               |
| HSL panel                   | Mode label, band name                | system 10 pt, 9 pt semibold | `tool-label`, `eyebrow`    | Lato 10, Lato Bold 10 |
| Colour grading panel        | Column and control spacing           | 14 (10 compact)             | `spacing-sm`, `spacing-md` | 8, 16                 |
| Film panel                  | Row spacing, chip and card padding   | 10; 10 × 5; 10 × 7; 6       | `spacing-sm`, `spacing-md` | 8, 16                 |
| Presets panel               | Field and Save radius                | 7                           | `radius-sm`, `radius-md`   | 6, 8                  |
| Presets panel               | Row spacing, field and row padding   | 10; 7 vertical; 12 for Save | `spacing-sm`, `spacing-md` | 8, 16                 |

Sizes that belong to one component and have no token of their kind (the colour wheel's 18 pt puck, the dock's 36 pt circle, panel radii of 14 and tile radii of 5, the filmstrip's 44 pt tile and 48 pt band) are listed in each component's contract under `docs/design/maple-ui/components/`.

## 2. The Pro palette against the generated set

`MapleTheme/ProTokens.swift` declares 21 statics: 12 colours, one colour function, 3 glass constants and 5 motion durations.

### Colours

Nearest is by sRGB distance, against the 17 generated colour tokens and against the 13 colours of the generated Transit dark theme.

| Pro static             | Value     | Nearest generated token | Its value | Distance | Nearest Transit dark | Its value | Distance |
| ---------------------- | --------- | ----------------------- | --------- | -------- | -------------------- | --------- | -------- |
| `ProTokens.bg`         | `#15130F` | `image-canvas`          | `#141210` | 2        | `photo`              | `#141210` | 2        |
| `ProTokens.canvasAlt`  | `#08070A` | `image-canvas`          | `#141210` | 17       | `photo`              | `#141210` | 17       |
| `ProTokens.panel`      | `#1D1B17` | `bg`                    | `#1c1917` | 2        | `base`               | `#1c1917` | 2        |
| `ProTokens.border`     | `#322D26` | `surface-alt`           | `#2e2c2a` | 6        | `float`              | `#312c27` | 2        |
| `ProTokens.borderHi`   | `#4A443B` | `border`                | `#44403c` | 7        | `line`               | `#39342f` | 26       |
| `ProTokens.text`       | `#F2EFE9` | `text-main`             | `#e7e5e4` | 16       | `button`             | `#dddad8` | 34       |
| `ProTokens.textMuted`  | `#A8A097` | `text-muted`            | `#a8a29e` | 7        | `done`               | `#4fb37a` | 96       |
| `ProTokens.textDim`    | `#6E675E` | `border-hi`             | `#5a5552` | 29       | `done`               | `#4fb37a` | 87       |
| `ProTokens.accent`     | `#C4493A` | `primary`               | `#c4493a` | 0        | `active`             | `#e2574c` | 38       |
| `ProTokens.curveRed`   | `#D1584A` | `primary`               | `#c4493a` | 25       | `active`             | `#e2574c` | 17       |
| `ProTokens.curveGreen` | `#5AA361` | `success-text`          | `#4ade80` | 69       | `done`               | `#4fb37a` | 32       |
| `ProTokens.curveBlue`  | `#4F7FC4` | `text-muted`            | `#a8a29e` | 103      | `done`               | `#4fb37a` | 90       |

`ProTokens.accent(_ alpha:)` returns `#C4493A` at the given alpha, 0 to 255. The shared components that used it now take `primary` at the same alpha: 40/255 for a selected fill, 26/255 for a selected list row.

The generated colour tokens, for reference:

| Token           | Value     |
| --------------- | --------- |
| `bg`            | `#1c1917` |
| `surface`       | `#262524` |
| `surface-alt`   | `#2e2c2a` |
| `surface-hover` | `#3a3836` |
| `sidebar`       | `#292524` |
| `input-bg`      | `#1c1917` |
| `image-canvas`  | `#141210` |
| `text-main`     | `#e7e5e4` |
| `text-muted`    | `#a8a29e` |
| `border`        | `#44403c` |
| `border-hi`     | `#5a5552` |
| `primary`       | `#c4493a` |
| `primary-dim`   | `#422016` |
| `warn`          | `#fbbf24` |
| `success-text`  | `#4ade80` |
| `error-text`    | `#f87171` |
| `star`          | `#ef9f27` |

### Glass

| Pro static             | Value | Generated token |
| ---------------------- | ----- | --------------- |
| `ProGlass.blurRadius`  | 20 pt | none            |
| `ProGlass.opacity`     | 0.72  | none            |
| `ProGlass.tintOpacity` | 0.06  | none            |

The generated tokens have no glass or opacity values.

### Motion

| Pro static                 | Value  | Curve named in its comment |
| -------------------------- | ------ | -------------------------- |
| `ProMotion.recede`         | 180 ms | ease-out                   |
| `ProMotion.hudIn`          | 120 ms | ease-out                   |
| `ProMotion.hudOut`         | 600 ms | ease-in                    |
| `ProMotion.groupCrossFade` | 120 ms | ease-in-out                |
| `ProMotion.cardCollapse`   | 260 ms | ease-in-out                |

The generated motion tokens, for reference:

| Token           | Duration | Curve                            |
| --------------- | -------- | -------------------------------- |
| `drawer`        | 240 ms   | `cubic-bezier(0.22, 1, 0.36, 1)` |
| `push`          | 320 ms   | `cubic-bezier(0.32, 0.72, 0, 1)` |
| `sheet-present` | 320 ms   | `cubic-bezier(0.32, 0.72, 0, 1)` |
| `sheet-dismiss` | 280 ms   | `cubic-bezier(0.32, 0.72, 0, 1)` |
| `group-swap`    | 120 ms   | `ease-in-out`                    |
| `chrome-hide`   | 180 ms   | `ease-out`                       |
| `filter-fade`   | 120 ms   | `linear`                         |

`ProMotion.groupCrossFade` and the generated `group-swap` are both 120 ms ease-in-out. No other Pro duration equals a generated one.

## 3. The generated Transit tokens

`TransitTokens` is generated into `MapleUIAtoms/Generated/TransitTokens.swift` and no Apple view reads it today.

| Role       | Dark      | Light     |
| ---------- | --------- | --------- |
| `base`     | `#1c1917` | `#ececec` |
| `side`     | `#211e1b` | `#e4e4e4` |
| `raised`   | `#262524` | `#f6f6f6` |
| `float`    | `#312c27` | `#fbfbfb` |
| `photo`    | `#141210` | `#8a8a8a` |
| `selected` | `#40271f` | `#f0d9d3` |
| `line`     | `#39342f` | `#d2d2d2` |
| `ink`      | `#dddad8` | `#141414` |
| `button`   | `#dddad8` | `#141414` |
| `onButton` | `#1c1917` | `#f6f6f6` |
| `active`   | `#e2574c` | `#a8361f` |
| `changed`  | `#e0a93c` | `#8a5a12` |
| `done`     | `#4fb37a` | `#276b44` |

`marker` is `#c4493a` in both themes, the same value as `primary` and `ProTokens.accent`. Views read it as `MuiTokens.marker`: the tone curve's focus rings and the preview rail's current frame do today. Ink is applied at four strengths: 1, 0.76, 0.64 and 0.32.

Transit has no separate colours for secondary text: it draws `ink` at one of the four strengths. The distance columns in section 2 compare against Transit's solid colours only, so for the three text rows (`text`, `textMuted`, `textDim`) they say nothing useful. What dark `ink` (`#dddad8`) comes to at each strength, over the two surfaces text most often sits on:

| Ink strength | Over `base` `#1c1917` | Over `raised` `#262524` |
| ------------ | --------------------- | ----------------------- |
| 1            | `#dddad8`             | `#dddad8`               |
| 0.76         | `#afacaa`             | `#b1afad`               |
| 0.64         | `#989593`             | `#9b9997`               |
| 0.32         | `#5a5755`             | `#615f5e`               |

## 4. How many colours views state themselves

From `python3 tools/check_ui_tokens.py --totals` at the time of writing:

| Module             | Hard-coded colours | Files  |
| ------------------ | ------------------ | ------ |
| `MapleEditorUI`    | 47                 | 12     |
| `MapleUIMolecules` | 27                 | 10     |
| `MapleLibraryUI`   | 9                  | 3      |
| `MapleUITemplates` | 6                  | 3      |
| `MapleCanvasUI`    | 4                  | 2      |
| `MapleUIAtoms`     | 1                  | 1      |
| **Total**          | **94**             | **31** |

`MapleUIOrganisms` and `MapleUIPages` have none. Most of the 94 are white and black at an opacity (thumbs, scrims, shadows) and the channel colours of plots. The count does not include colours read from `ProTokens`: those are in `MapleTheme`, and section 2 lists them.

## 5. The folder screen's sizes (#6791)

The 5.4 folder screen uses sizes that have no token yet. The views name them as constants: the gap between photos (2 pt), the day gutter (192 pt, or 136 pt under 1063 pt of content), the widths where the head stacks (600 pt) and where the filter field shows its shortcut (1000 pt), the filter field (200 or 116 pt) and the path line's height (56 pt).
