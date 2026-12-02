# Tool Dock

**Tier:** Organism

## Purpose

The editor's tools as one rail of round buttons: the tool groups, a divider, and the tools that
have no slider of their own (Crop, Tone Curve, Film, Geometry, Mask, Presets, Heal). It is the
way to pick what the inspector shows, and it marks which tools hold an edit.

On Apple there is one dock, `MuiToolDock` (`Organisms/MuiToolDock.swift`). The editor draws it
through `EditorToolDock`, a binding in MapleEditorUI that lists the groups and tools, says which
is selected and which hold an edit, arms a group or tool on a tap, passes the editor's palette
and plays its selection haptic. The web has `lib/ui/tool-dock/` and Windows has `MuiToolDock.cs`.

Apple's dock is the editor's own since it became the shared one. Web's follows it; what still
differs is listed under Platform differences.

## Variants

- **Horizontal:** along a bottom inspector, 72 pt tall, filling the width and scrolling sideways.
- **Vertical:** beside a trailing inspector, 64 pt wide, up to 520 pt tall and scrolling.

Both have the same entries in the same order, the same selection and the same identifiers. The
dock is a rounded panel with a 14 pt radius.

## States

- **Default button:** a 36 pt circle with a hairline outline, the icon inside and a 9 pt label
  under it.
- **Selected:** the circle fills with `primary` at 16% and is outlined in `primary`; the icon and
  the label turn `primary`, and the label is semibold. The host says which items are selected,
  so a group and a tool can be selected at once.
- **Modified:** a 5 pt `primary` dot at the lower right of the circle, when the host says the
  tool or group holds an edit.
- **Becoming selected:** the dock tells its host when an item becomes the selected one, however
  that happened. The editor plays a selection haptic on iPhone and iPad.

An item cannot be disabled, hidden or given a tooltip. A host leaves out a tool that does not
work yet.

## Tokens used

- Selected fill, outline, icon, label and the modified dot: `primary`
- Spacing between buttons, inside a button and around the divider: `spacing-xs`
- Dock panel: `surface`. Button fill: `surface-alt`. Outline and divider: `border`. Icon:
  `text-main`. Label: `text-muted`

The five fills and text colours are a palette a host can replace. The editor passes its own:

| Property            | Editor value     | Token         | Token value |
| ------------------- | ---------------- | ------------- | ----------- |
| Dock panel          | `#15130F` at 72% | `surface`     | `#262524`   |
| Button fill         | `#1D1B17`        | `surface-alt` | `#2e2c2a`   |
| Outline and divider | `#322D26`        | `border`      | `#44403c`   |
| Icon                | `#F2EFE9`        | `text-main`   | `#e7e5e4`   |
| Label               | `#A8A097`        | `text-muted`  | `#a8a29e`   |

Values with no matching token, kept as they were in the editor: 14 pt panel radius, 10 pt end
padding, 36 pt circle, 52 pt button width, 9 pt system label, 0.5 pt outline, 5 pt dot.

## Props

- Apple (`MuiToolDock`):
  - `entries`: items and dividers. An item has an `id`, a `label`, `isSelected`, `isModified`
    and an accessibility `identifier`.
  - `horizontal`
  - `palette`
  - `identifier`, the accessibility identifier of the dock
  - `onSelect`, given the item's `id`
  - `onBecameSelected`
  - `icon`, the host's drawing of an item's icon. `MuiToolDockSymbol` draws a symbol name at the
    dock's size for a host with no glyph of its own.
- Web (`mui-tool-dock`):
  - Inputs: `entries`: items and dividers. An item has an `id`, a `label`, an `icon` name,
    `selected`, `modified` and a `testId`. `orientation`, `horizontal` or `vertical`; `testId`,
    the identifier of the dock
  - Outputs: `toolSelected`, given the item's `id`; `becameSelected`, given the `id` of an item
    that became selected

The host owns the selection: the dock reports a tap and changes nothing itself.

## Accessibility

- The dock is one container labelled "Editor tools".
- Each item is a button labelled with its label, with the selected trait when selected, and the
  identifier its host gives it. The editor's are `editor-dock-group-` and `editor-dock-tool-`
  followed by the group's or tool's name, and the dock's is `editor-tool-dock`. UI tests find
  the controls by these.

## Platform differences

These are kept on purpose; they are not gaps to close.

- **Icons.** Apple's host draws each icon, so a custom glyph and a symbol name can sit together.
  On Web both kinds are names in one icon registry, so an item names its icon.
- **Palette.** Apple takes five colours as a palette value. Web takes the same five as CSS
  custom properties (`--mui-tool-dock-panel`, `-button`, `-border`, `-icon`, `-label`), each
  falling back to its token.
- **Height cap.** A host can lift the vertical dock's 520 pt cap on Web
  (`--mui-tool-dock-max-height`). A desktop browser window is tall enough to show every tool,
  and the Web editor shows them all there without scrolling.
- **Haptic.** Both report an item becoming selected; most browsers have no haptic to play.
