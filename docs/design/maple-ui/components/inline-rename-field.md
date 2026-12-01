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
`lib/ui/inline-rename-field/` and Windows has `MuiInlineRenameField.cs`.

Apple's behaviour is ahead of Web and Windows since the app's field became the shared one. The
differences are listed under Variants and States, and #6310 tracks bringing Web to match.

## Variants

- **Apple:** the edit-mode field alone. The host decides where the name sits, how it looks at
  rest and how editing starts.
- **Web and Windows:** a label that swaps to an input when clicked, so the resting label is part
  of the component.

The Apple field takes a font from its host, so it matches the label it replaces.

## States

- **Editing:** the field holds the full file name and takes focus when it appears. A host can turn
  the focus off, as the gallery does.
- **Submit (Return)**, on Apple:
  - A blank name is ignored and the field stays open.
  - An unchanged name cancels.
  - A name with a different extension opens the extension warning.
  - Any other name is committed.
- **Extension warning** (Apple only): a line saying the file keeps its format, with "Cancel" and
  "Rename Anyway". Cancel returns to editing and Rename Anyway commits. The host supplies the
  test for whether two names differ in extension; without one, no rename warns.
- **Error** (Apple only): a line under the field with the host's reason for the last failed
  commit.
- **Cancel:** Escape cancels on every platform.
- **Blur:** Web and Windows commit when the field loses focus, and Web shows a check mark beside
  the label after a commit. Apple does neither.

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
  - Inputs: `value` (two-way), `ariaLabel`, `disabled`
  - Outputs: `renamed`
- Windows (`MuiInlineRenameField`):
  - `Value`, `AccessibleLabel`, `StartEditing()`
  - Events: `Renamed`

## Accessibility

- The field is labelled "Filename".
- Apple gives each part an identifier built from the host's `idPrefix`: `-field`, `-error`,
  `-extension-warning`, `-extension-cancel` and `-extension-confirm`. UI tests find the parts by
  these, so a host must keep its prefix stable.
- The extension warning is one container, so assistive technology reads its line and both buttons
  together.
- The error line is plain text under the field and is read in order after it.
