# Filmstrip Row

**Tier:** Molecules-L2

## Purpose

A horizontal band of small square thumbnails along the bottom of a photo, for moving between the
photos of the current set. The preview shows it on compact displays, where there is no room for
the [Filmstrip Rail](filmstrip-rail.md).

On Apple there is one row, `MuiFilmstripRow` (`MoleculesL2/MuiFilmstripRow.swift`), with its
thumbnail drawn by `MuiFilmstripTile`. The preview mounts it through `AssetFilmstrip`, a binding
in MapleEditorUI that loads each thumbnail. The Filmstrip organism (`MuiFilmstrip`) is this row or
the rail, chosen by an orientation. The web has `lib/ui/filmstrip-row/` and `lib/ui/filmstrip/`,
and Windows has `MuiFilmstripRow.cs`.

Apple's row is the app's own since it became the shared one, and differs from Web's. The
differences are listed below, and #6310 tracks bringing Web to match.

## Variants

There is one variant: a 48 pt band of 44 pt square tiles, 4 pt apart, inset 12 pt at each end,
scrolling sideways. Web's row is a strip of small media cells.

## States

- **Active item:** its tile has a 1.5 pt `primary` inset stroke.
- **Loading thumbnail:** the tile shows its placeholder fill, and the image fades in when the
  host supplies it.
- **Many items:** the band scrolls sideways. Tiles are made as they scroll into view.

## Tokens used

- Band background: `bg`
- Tile placeholder: `surface-alt`. Active stroke: `primary`
- Gap between tiles: `spacing-xs`

Values with no matching token, kept as they were in the app:

| Property      | Value  | Nearest token              | Token value |
| ------------- | ------ | -------------------------- | ----------- |
| End inset     | 12 pt  | `spacing-sm`, `spacing-md` | 8, 16       |
| Tile radius   | 2 pt   | `radius-xs`                | 4           |
| Tile and band | 44, 48 | none                       | —           |
| Active stroke | 1.5 pt | none                       | —           |

## Props

- Apple (`MuiFilmstripRow`):
  - `items`, any identifiable values
  - `activeId`
  - `identifier`, the accessibility identifier of the band
  - `label`, the accessibility label of an item
  - `onSelect`
  - `tile`, the host's drawing of one thumbnail, given the item, whether it is active and the
    tile's shape. A host that decodes its own images returns `MuiFilmstripTile(image:…)`, and a
    host with image URLs returns `MuiFilmstripTile(item:…)`.
- Apple (`MuiFilmstrip`): the same, plus `orientation`.
- Web (`mui-filmstrip-row`):
  - Inputs: `items`, `activeId` (two-way)
  - Outputs: `activated`

On Apple the host owns the selection: the row reports a tap and does not change the active item
itself. Web's row sets its own `activeId`.

## Accessibility

- Each thumbnail is a button labelled by the host (the app uses the file name), with the selected
  trait on the active one.
- The band carries the host's identifier; the app's is `editor-filmstrip`.
