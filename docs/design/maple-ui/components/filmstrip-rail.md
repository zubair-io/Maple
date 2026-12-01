# Filmstrip Rail

**Tier:** Molecules-L2

## Purpose

A floating vertical filmstrip: a panel of landscape thumbnails on the leading edge of the canvas,
for moving between the photos of the current set without leaving the photo. It is as tall as its
thumbnails up to a cap, so a few photos make a short rail that the host centers vertically.

On Apple there is one rail, `MuiFilmstripRail` (`MoleculesL2/MuiFilmstripRail.swift`), with its
thumbnail drawn by `MuiFilmstripTile`. The editor and the preview mount it through
`AssetFilmstripRail`, a binding in MapleEditorUI that loads each thumbnail and passes the
editor's palette. The web has `lib/ui/filmstrip-rail/` and Windows has `MuiFilmstripRail.cs`.

Apple's rail is the editor's own since it became the shared one, and differs from Web's. The
differences are listed below, and #6310 tracks bringing Web to match.

## Variants

There is one variant. The rail is 110 pt wide with 94 × 63 pt thumbnails, 6 pt apart, inside
8 pt of padding and a 14 pt corner radius. Its scroll area is capped at 460 pt.

Web's rail is a 96 px column of small media cells with the toggle above them.

## States

- **Expanded:** the panel and, just past its trailing edge, a small chevron tab.
- **Collapsed:** the panel slides fully off the leading edge and only the tab stays, with its
  chevron flipped. The slide takes 0.25 s. The thumbnails are removed while collapsed, so none
  load while hidden. The rail keeps this state itself.
  - On the web the cells are hidden in place and the toggle stays above them; the host can read
    and set the collapsed state.
- **Active item:** its tile has a 2 pt `primary` inset stroke.
- **Loading thumbnail:** the tile shows its placeholder fill until the host supplies an image.
- **Many items:** past the cap, the thumbnails scroll inside the panel.

## Tokens used

- Active stroke: `primary`
- Panel padding and spacing: `spacing-sm`. Tab corner radius: `radius-sm`
- Panel and tab fill: `surface`. Tile placeholder: `surface-alt`. Chevron: `text-muted`

The three fills are a palette a host can replace. The editor passes its own:

| Property         | Editor value     | Token         | Token value |
| ---------------- | ---------------- | ------------- | ----------- |
| Panel and tab    | `#15130F` at 72% | `surface`     | `#262524`   |
| Tile placeholder | `#1D1B17`        | `surface-alt` | `#2e2c2a`   |
| Chevron          | `#A8A097`        | `text-muted`  | `#a8a29e`   |

Values with no matching token, kept as they were in the editor: 14 pt panel radius, 5 pt tile
radius, 6 pt thumbnail gap, 36 pt tab height, 20 pt tab width.

## Props

- Apple (`MuiFilmstripRail`):
  - `items`, any identifiable values
  - `activeId`
  - `palette`
  - `identifierPrefix`, which names the accessibility identifiers for this host
  - `label`, the accessibility label of an item
  - `onSelect`
  - `tile`, the host's drawing of one thumbnail, given the item, whether it is active and the
    tile's shape. A host that decodes its own images returns `MuiFilmstripTile(image:…)`.
- Web (`mui-filmstrip-rail`):
  - Inputs: `items`, `activeId` and `collapsed` (two-way)
  - Outputs: `activated`

On Apple the host owns the selection: the rail reports a tap and does not change the active item
itself. Web's rail sets its own `activeId`.

## Accessibility

- Each thumbnail is a button labelled by the host (the editor uses the file name), with the
  selected trait on the active one.
- The tab is a button labelled "Collapse filmstrip" or "Expand filmstrip".
- While collapsed, the panel is hidden from assistive technology.
- Identifiers are built from the host's `identifierPrefix`: `-filmstrip-rail` and
  `-filmstrip-tab`. The editor uses `editor` and the preview uses `preview`.
