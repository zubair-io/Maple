# Crop Overlay

**Tier:** Organism

## Purpose

The on-canvas half of the crop tool: a dimmed mask outside the crop, the crop frame, a
rule-of-thirds grid and handles on the corners and edges, over the uncropped photo. Dragging a
handle resizes the crop, and dragging inside it moves the crop.

On Apple this is an editor component, not a design-system one. `CropOverlay`
(`MapleEditorUI/CropOverlay.swift`) is the only crop overlay. Its mask, frame, grid and handle
dots are drawn by the core overlay renderer (`raw_core::canvas::overlay`, see
`docs/pipeline.md` § Canvas overlays) into a layer of their own above the canvas, on the GPU when
it is available and on the CPU otherwise. SwiftUI keeps only the drag gesture and one accessible
element per handle. Maple UI does not depend on the core, so it has no crop overlay: a second
drawing in SwiftUI would be a duplicate of this one.

The web has one crop overlay too, the editor's own (`components/crop-overlay/`, drawn in SVG).
Its design-system `mui-crop-overlay` was removed (#6337): only the gallery reached it. Windows
has `MuiCropOverlay` in its design system.

## Variants

There is one variant. The overlay covers the canvas area and places itself on the photo's fit
footprint. While the crop tool is armed the canvas shows the whole photo at fit, rotated by the
straighten angle, and the overlay stays upright above it.

## States

- **Idle:** mask, frame, grid and the four corner dots.
- **Dragging a handle:** the dragged edges of the frame are emphasised. A corner or edge resizes
  the crop; with a fixed aspect preset selected the crop keeps that ratio.
- **Dragging inside the crop:** the whole crop moves and keeps its size.
- **A drag that starts outside every handle** does nothing.
- A whole drag is one undo step. Crop edits redraw only the overlay; the cropped photo renders
  once, when the tool is put away.

## Tokens used

The overlay reads no generated tokens. Its colours and sizes are set by the core overlay
renderer, so every platform that draws through it gets the same overlay: a dimmed photo outside
the crop, a frame, a rule-of-thirds grid and 12 pt corner dots.

- Handle grab radius: 14 pt, the same as the web editor's overlay.

## Props

- Apple (`CropOverlay`):
  - `state`, the editor state. The overlay reads the crop, the selected aspect preset and the
    photo's size from it, and writes the crop back.

## Accessibility

- The overlay is one container labelled "Crop and straighten" (`editor-crop-overlay`).
- Each handle is an element of its own, sized to its grab area and placed over the handle:
  "Top-left crop handle", "Top-right crop handle", "Bottom-left crop handle", "Bottom-right crop
  handle", "Top crop edge", "Bottom crop edge", "Left crop edge" and "Right crop edge". Their
  identifiers are `editor-crop-handle-` followed by the handle's name.
- The drawn layer is hidden from assistive technology, since the elements above describe it.
- Straighten, the aspect presets, Reset and Done are in the Crop Toolbar, which is reachable
  without the overlay.

## Platform differences

These are kept on purpose; they are not gaps to close.

- **Desktop drawing.** The desktop editor (GPUI, `src/desktop`) paints the core renderer's
  primitives as GPUI quads: the mask outside the crop becomes the four bands around it, and the
  corner dots become rounded quads. The handle elements, labels and identifiers are Apple's.
  Its photo and overlay are inset together by Apple's crop margins (76 pt at the top, 32 pt on
  the other sides, and 16 pt clear of the side controls).
- **Desktop straighten.** GPUI cannot draw an image rotated, so the desktop editor does not
  rotate the shown photo as Apple does. Each straighten tick presents the photo again from the
  develop it already holds on the GPU, at the new angle, without developing it again.
- **Desktop toolbar.** Beside the overlay, the desktop toolbar wraps its presets onto a second
  row and puts Reset and Done on a row of their own below the straighten slider (see the Crop
  Toolbar).
