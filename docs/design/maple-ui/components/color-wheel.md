# Color Wheel

**Tier:** Molecules-L1

## Purpose

A round pad for picking a hue and a saturation together. The angle of the puck is the hue and its
distance from the centre is the saturation, so the centre means "no tint". Color grading uses one
wheel each for shadows, midtones and highlights.

On Apple there is one wheel, `MuiColorWheel` (`Molecules/MuiColorWheel.swift`), with its geometry
in `MuiColorWheelMath`. The editor's color grading panel and the Maple UI panel both draw it. The
web has `lib/ui/color-wheel/` and Windows has `MuiColorWheel.cs`.

Apple's behaviour is ahead of Web and Windows since the editor's wheel became the shared one. The
differences are listed under States and Accessibility, and #6310 tracks bringing Web to match.

## Variants

There is one variant. The wheel is always a circle and fills the smaller side of the space its
host gives it. The color grading panels give it 76 × 76 pt.

## States

- **Default:** the hue ring, a white centre fading out to the rim, and the puck at the current
  value.
  - Apple: an 18 pt puck filled with the current colour, with a 2 pt white outline and a soft
    shadow.
  - Web: a 10 px white puck with a 2 px outline in `text-main`.
- **Dragging:** the puck follows the pointer, and the value changes on every move. A touch
  outside the rim is held at full saturation.
  - Apple keeps hue and saturation as continuous values, and reads the hue from the angle even at
    the centre. It tells its host once before the first change of a drag (`onCommit`) and once
    when the drag ends (`onEnd`), so a host can make the whole drag one undo step. A drag that is
    interrupted still reports its end.
  - Web and Windows round both values to whole numbers, and keep the previous hue while the puck
    is at the centre. They report each change and have no start or end callbacks.
- **Disabled:** drawn at 45% opacity, takes no input and no focus.

## Tokens used

The wheel reads no generated tokens. Its colours are the hue ring itself, white, and the current
colour, which no token describes.

- Puck: 18 pt across, 2 pt white outline, black shadow at 45% with a 1.5 pt radius
- Disabled opacity: 0.45

Web outlines its puck in `text-main`.

## Props

- Apple (`MuiColorWheel`):
  - `label`, the accessibility label
  - `hue` (binding), degrees from 0 up to 360
  - `saturation` (binding), 0 to 100
  - `disabled`
  - `onCommit`, called once before a drag's first change and before each nudge
  - `onEnd`, called once after a drag and after each nudge
- Web (`mui-color-wheel`):
  - Inputs: `value` (two-way, a hue and saturation pair), `size`, `ariaLabel`, `disabled`
- Windows (`MuiColorWheel`):
  - `Hue`, `Saturation`, `WheelSize`, `AccessibleLabel`
  - Events: `ValueChanged`, `ResetRequested`

## Accessibility

- The wheel is one element, labelled by its host (for example "Shadows colour wheel"). Its value
  reads as "Hue N degrees, saturation N percent".
- Keyboard, when focused: Left and Right change the hue, Up and Down change the saturation.
  - Apple steps by 2 on every platform, and each key press reports a start and an end like a
    drag.
  - Web and Windows step by 1.
- Apple also offers the assistive adjust action: increment and decrement move the hue.
