# Presets Panel

**Tier:** Organism

## Purpose

The list of presets: name and save the current edit as a preset, then apply or delete presets
from a scrolling list of built-in and saved ones. The editor shows it in a bottom sheet on
iPhone and iPad and in a popover on the Mac.

On Apple there is one panel, `MuiPresetsPanel` (`Organisms/MuiPresetsPanel.swift`). The editor
draws it through `EditorPresets`, a binding in MapleEditorUI that loads the saved presets from
the preset store, says what a save would capture, applies a preset as one undo step, and saves
and deletes through the store. The web has `lib/ui/presets-panel/`, drawn by the web editor
through its own `app-presets-panel` binding in the same way, and Windows has
`MuiPresetsPanel.cs`.

Apple and Web behave the same.

## Variants

There is one variant: a title, a name field with a Save button, a line saying what a save would
capture, and a scrolling list with a "Built-in" and a "Saved" section. It fills the space it is
given.

## States

- **Nothing to save:** the hint says so and Save is disabled and muted. Save is also disabled
  until the name is usable. The host decides both.
- **Ready to save:** Save turns `primary`. Return in the name field saves too.
- **Loading:** the Saved section shows "Loading…".
- **Nothing saved:** the Saved section shows a line asking for a name above.
- **Error:** a line in `error-text` under the hint, with the host's reason.
- **Delete, step one:** the ✕ on a saved preset turns its row into "Delete “name”?" with a
  confirm and a cancel button. There is no system alert. Built-in presets have no ✕.
- **Delete, step two:** confirm reports the delete to the host; cancel restores the row.

## Tokens used

- Title: `sheet-title` type scale, `text-main`
- Name field: `row-label` type, `text-main`, `input-bg` fill, `border` outline
- Save button: `chip-label` type, `primary` or `text-muted`, `surface-alt` fill
- Hint and notes: `body` type, `text-muted`. Error: `error-text`
- Section names: `eyebrow` type, `text-muted`
- Rows: `surface-alt` fill, `radius-md` corners, `row-label` name, `body` summary in
  `text-muted`. Confirm-delete icon: `error-text`
- Padding around the panel: `spacing-md`. Row and field spacing: `spacing-sm`, `spacing-xs`

Every colour and every font is a generated token, so the panel has no palette. Values with no
matching token, kept as they were in the editor:

| Property                                                     | Value | Nearest token              | Token value |
| ------------------------------------------------------------ | ----- | -------------------------- | ----------- |
| Field and Save button radius                                 | 7 pt  | `radius-sm`, `radius-md`   | 6, 8        |
| Space between the panel's rows, field and row padding across | 10 pt | `spacing-sm`, `spacing-md` | 8, 16       |
| Field padding up and down                                    | 7 pt  | `spacing-sm`               | 8           |
| Save button padding across                                   | 12 pt | `spacing-sm`, `spacing-md` | 8, 16       |
| Space between list rows                                      | 6 pt  | `spacing-xs`, `spacing-sm` | 4, 8        |
| Icon button                                                  | 24 pt | none                       | —           |

## Props

- Apple (`MuiPresetsPanel`):
  - `builtIn` and `saved`, each a list of items with an `id`, a `name` and a `summary` such as
    "3 settings"
  - `isLoading`
  - `draftName` (binding)
  - `canSave`
  - `saveHint`
  - `errorText` (optional)
  - `identifier`, the accessibility identifier of the panel
  - `onSave`, `onApply` and `onDelete`, the last two given the preset's `id`
- Web (`mui-presets-panel`):
  - Inputs: `builtIn` and `saved`, each a list of items with an `id`, a `name` and a `summary`;
    `loading`, `draftName` (two-way), `canSave`, `saveHint`, `errorText`,
    `showTitle` (on by default; off when the host already names the panel), and `testId`, the
    panel's identifier
  - Outputs: `saveRequested`, and `applied` and `deleted`, each given the preset's `id`

## Accessibility

- The name field is labelled "New preset name" and the button "Save preset".
- Each preset row is a button labelled "Apply preset" and its name. Its delete button is labelled
  "Delete preset" and its name, the confirm button "Confirm delete" and its name, and the cancel
  button "Cancel delete".
- Identifiers: `preset-name-input`, `preset-save`, `preset-save-hint`, `presets-error`,
  `presets-loading`, `presets-empty`, and `preset-apply-`, `preset-delete-`,
  `preset-delete-confirm-` and `preset-delete-cancel-` followed by the preset's `id`. The panel
  carries its host's identifier; the Apple editor's is `editor-presets-panel` and the Web
  editor's is `presets-panel`. UI tests find the controls by these. They are accessibility
  identifiers on Apple and `data-testid`s on Web.
