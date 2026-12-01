# Film Panel

**Tier:** Organism

## Purpose

The control surface of the Film tool: choose a film look from a catalog grouped into categories,
or none, and set how strongly it applies. It takes the place of the slider stack while the tool
is selected, because the look is a pick from a list and not a slider value.

On Apple there is one panel, `MuiFilmPanel` (`Organisms/MuiFilmPanel.swift`). It draws the
category chips and the selected category's looks, and its host supplies the controls underneath.
The editor draws it through `EditorFilmLooks`, a binding in MapleEditorUI that reads the
generated film catalog, applies a look as one undo step, and supplies the Strength
[Living Slider](living-slider.md) while a look is applied. The web has `lib/ui/film-panel/` and
Windows has `MuiFilmPanel.cs`.

Apple's panel is the editor's own since it became the shared one, and differs from Web's. The
differences are listed below, and #6310 tracks bringing Web to match.

## Variants

- **List** (the default): the selected category's looks as rows in a 240 pt scrolling list, with
  "None" pinned first.
- **Compact** (a phone): the same looks as a sideways-scrolling row of cards, with "None" first.

In both, a scrolling row of capsule chips above picks the category, and only one category's
looks show at a time.

Web's panel is a chip row over a grid of look cards with thumbnails and a Strength slider it
draws itself, with an empty state when there are no looks.

## States

- **Category selected:** a `primary` label in semibold, a `primary` fill at 16% and a `primary`
  outline. Others have a muted label and a hairline outline.
- **Look selected:**
  - In the list: a `primary` label in semibold, a `primary` fill at 10% and a check mark at the
    trailing end.
  - In the strip: a `primary` label and outline, a `primary` fill at 16% and a small check mark.
- **No look applied:** "None" is the selected row or card.
- A tap on a look or on "None" is reported to the host; the panel changes nothing itself.

## Tokens used

- Selected labels, fills, outlines and check marks: `primary`
- Row corners: `radius-sm`. Card corners: `radius-md`
- Row padding across and the gap before the check mark: `spacing-sm`, `spacing-xs`
- Look text: `text-main`. Category label: `text-muted`. Outlines: `border`. Card fill:
  `surface-alt`

The four text and fill colours are a palette a host can replace. The editor passes its own:

| Property       | Editor value | Token         | Token value |
| -------------- | ------------ | ------------- | ----------- |
| Look text      | `#F2EFE9`    | `text-main`   | `#e7e5e4`   |
| Category label | `#A8A097`    | `text-muted`  | `#a8a29e`   |
| Outlines       | `#322D26`    | `border`      | `#44403c`   |
| Card fill      | `#1D1B17`    | `surface-alt` | `#2e2c2a`   |

Values with no matching token, kept as they were in the editor: 10 pt between the rows of the
panel, 6 pt between chips and cards, 10 by 5 pt chip padding, 10 by 7 pt card padding, 6 pt row
padding up and down, the system 11 and 12 pt labels, the 240 pt list height and the 64 pt
minimum card width.

## Props

- Apple (`MuiFilmPanel`):
  - `categories`, each with an `id` and a `label`
  - `selectedCategoryId`
  - `looks`, the selected category's looks, each with an `id` and a `name`
  - `selectedLookId`, or none when no look is applied
  - `compact`
  - `palette`
  - `identifier`, the accessibility identifier of the panel
  - `onSelectCategory`, and `onSelectLook`, which is given the look's `id` or none for "None"
  - `footer`, the host's controls under the looks
- Web (`mui-film-panel`):
  - Inputs: `categories`, `looks`, and two-way `strength`, `activeCategoryId` and
    `selectedLookId`
  - Outputs: `looksApplied`

## Accessibility

- The panel is one container, and the category row and the card strip are containers inside it.
- Each category chip is a button labelled with its name. Each look is a button labelled with its
  name and "film look". Both carry the selected trait when selected.
- Identifiers: `film-category-row`, `film-category-` followed by the category's `id`,
  `film-look-none`, `film-look-row-` followed by the look's `id`, and `film-look-strip`. The
  panel carries its host's identifier; the editor's is `editor-film-section`. UI tests find the
  controls by these.
