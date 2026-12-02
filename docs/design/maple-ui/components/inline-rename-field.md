# Inline Rename Field

**Tier:** Molecules-L1

## Purpose

The text field a file name turns into while it is being renamed in place. It holds the rename
mechanics once: seeding the draft, taking focus, deciding what a submit means, warning about a
changed extension, and showing why a rename failed. It does not rename anything itself. The host
commits and cancels through two callbacks.

On Apple this is `MuiInlineRenameField` (`Molecules/MuiInlineRenameField.swift`). It is the field
only: a host shows its own label and mounts the field while editing. The app's grid caption and
info panel mount it through `AssetRenameField`, and the Maple UI media cell and info panel mount it
through `MuiRenamableName`, which adds a click-to-edit label. The web has
`lib/ui/inline-rename-field/`, the same field alone; the web media cell shows its own label and
mounts the field while renaming. Windows has `MuiInlineRenameField.cs`.

Apple and Web behave the same. Windows is behind both; its differences are listed under
Variants and States. The places where Apple and Web differ on purpose are under Platform
differences.

## Variants

- **Apple and Web:** the edit-mode field alone. The host decides where the name sits, how it
  looks at rest and how editing starts.
- **Windows:** a label that swaps to an input when clicked, so the resting label is part of the
  component.

The Apple field takes a font from its host, so it matches the label it replaces.

## States

- **Editing:** the field holds the full file name and takes focus when it appears. A host can turn
  the focus off, as the gallery does.
- **Submit (Return)**, on Apple and Web:
  - A blank name is ignored and the field stays open.
  - An unchanged name cancels.
  - A name with a different extension opens the extension warning.
  - Any other name is committed.
- **Extension warning** (Apple and Web): a line saying the file keeps its format, with "Cancel"
  and "Rename Anyway". Cancel returns to editing and Rename Anyway commits. The host supplies the
  test for whether two names differ in extension; without one, no rename warns.
- **Error** (Apple and Web): a line under the field with the host's reason for the last failed
  commit.
- **Cancel:** Escape cancels on every platform.
- **Blur:** Windows commits when the field loses focus. Apple and Web do not.

## Tokens used

- Text: `text-main`, in the host's font (`filename` type scale by default)
- Field fill: `input-bg`; outline: `border-hi`, 1 pt; corner radius `radius-xs`
- Field padding: `spacing-sm` across, `spacing-xs` up and down
- Error line: `error-text`, `body` type scale
- Warning line and its Cancel: `text-muted`; Rename Anyway: `primary`
- Space between the field, the error line and the warning: 6 pt. No spacing token has this
  value; the nearest are `spacing-xs` (4) and `spacing-sm` (8).

## Props

- Apple (`MuiInlineRenameField`):
  - `filename`, the name being edited
  - `font`
  - `idPrefix`, which names the accessibility identifiers for this host
  - `errorText` (optional)
  - `autofocus`
  - `changesExtension`, the host's test for a changed extension
  - `onCommit`, given the new name
  - `onCancel`
- Web (`mui-inline-rename-field`):
  - Inputs: `filename`, `idPrefix`, `errorText`, `autofocus`, `changesExtension`
  - Outputs: `committed`, given the new name, and `cancelled`
- Windows (`MuiInlineRenameField`):
  - `Value`, `AccessibleLabel`, `StartEditing()`
  - Events: `Renamed`

## Accessibility

- The field is labelled "Filename".
- Apple and Web give each part an identifier built from the host's `idPrefix`: `-field`,
  `-error`, `-extension-warning`, `-extension-cancel` and `-extension-confirm` (an accessibility
  identifier on Apple, a `data-testid` on Web). UI tests find the parts by these, so a host must
  keep its prefix stable.
- The extension warning is one container, so assistive technology reads its line and both buttons
  together.
- The error line is plain text under the field and is read in order after it.

## Platform differences

These are kept on purpose; they are not gaps to close.

- **Font.** Apple takes a font from its host. Web's field uses the `filename` type scale and a
  host restyles it with a class.
- **Selection.** Web selects the whole name when the field takes focus, as browsers' own rename
  fields do. Apple places the caret.
- **The Web editor's own field.** The Web editor still renames through its own
  `app-inline-rename-field`, which adds what a server-backed rename needs (a busy state and a
  Replace / Keep Both choice after a name collision) and commits on blur. It is not this
  component.
