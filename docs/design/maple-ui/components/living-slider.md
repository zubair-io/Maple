# Living Slider

**Tier:** Molecules-L1

## Purpose

The editor's slider: a label, a value readout and a track that can carry the gradient of what it
changes, so Temperature runs from blue to amber and Exposure from dark to light. A drag is
relative to where it started, so touching the slider never makes the value jump.

On Apple there is one slider, `MuiLivingSlider` (`Molecules/MuiLivingSlider.swift`), with its
math in `MuiLivingSliderMath`. The editor draws it through `EditorSlider`, a binding in
MapleEditorUI that passes the editor's palette and plays its haptics. The same view also draws the
[Drag Bar](drag-bar.md) ruler as two of its styles. The web has `lib/ui/living-slider/` and
Windows has `MuiLivingSlider.cs`.

Apple's behaviour is ahead of Web and Windows since the editor's slider became the shared one. The
differences are listed under States, Props and Accessibility, and #6310 tracks bringing Web to
match.

## Variants

- **Living** (the default): label and readout above an 8 pt capsule track with a 16 pt round
  thumb.
- **Bipolar:** a living slider whose range runs either side of its default. It adds a small notch
  at the middle of the track.
- **Gradient track:** the capsule is filled with the stops the host gives. Without stops it runs
  from the track colour to the highlighted track colour.
- **Drag bar** and **vertical drag bar** (Apple): the ruler styles, described in
  [drag-bar.md](drag-bar.md). They have no label row and no thumb.

## States

- **Default:** the readout is in the value colour and the thumb has no ring.
- **Modified** (Apple): when the value differs from the default, the readout turns `primary` and
  the thumb gains a 2 pt `primary` ring. Web and Windows do not mark a modified value.
- **Focused:** on Apple the thumb shows the same ring.
- **Dragging:** the value moves by the distance dragged, in proportion to the track.
  - Apple keeps a continuous value. Web and Windows snap it to `step`.
  - Apple reports the start and the end of an edit (`onEditingChanged`), then a commit, so a host
    can make a whole drag or a run of held keys one undo step.
- **Fine mode** (Apple): a 0.5 s long press scales the rest of the drag to 0.25×, starting from
  the value already shown. Web's living slider has no fine mode.
- **Reset:** a double tap or double click.
  - Apple sets the value to `defaultValue` itself.
  - Web only reports the request (`resetRequest`) and leaves the reset to its host.
- **Feedback moments** (Apple): the slider tells its host when the value crosses the default,
  reaches an end of the range, is reset, or enters fine mode. The editor turns these into haptics
  on iPhone and iPad. Web has no such report.
- **Disabled:** takes no input and no focus. Apple follows the surrounding view's enabled state;
  Web and Windows take a `disabled` input and dim the slider.

## Tokens used

- Label: `tool-label` type scale. Readout: `value-chip` type scale, with fixed-width digits.
- Readout when modified, thumb ring, ruler marker: `primary`
- Track outline, and the default track fill: `border` to `border-hi`
- Label and readout colour: `text-muted`
- Thumb: white, 16 pt, with a black shadow at 45%. Middle notch: white at 80%.

The four track and text colours are a palette a host can replace. The editor passes its own:

| Property        | Editor value | Token        | Token value |
| --------------- | ------------ | ------------ | ----------- |
| Track           | `#322D26`    | `border`     | `#44403c`   |
| Track highlight | `#4A443B`    | `border-hi`  | `#5a5552`   |
| Label           | `#A8A097`    | `text-muted` | `#a8a29e`   |
| Readout         | `#6E675E`    | `text-muted` | `#a8a29e`   |

## Props

- Apple (`MuiLivingSlider`):
  - `label`
  - `value` (binding)
  - `range`
  - `isBipolar`
  - `defaultValue`, the reset target and the notch for feedback
  - `gradient` (optional stops)
  - `displayValue` (optional), a readout the host formats itself, such as "6500 K"
  - `style`: `.living`, `.dragBar` or `.verticalDragBar`
  - `palette`
  - `onFeedback`
  - `onCommit` and `onEditingChanged`
- Web (`mui-living-slider`):
  - Inputs: `value` (two-way), `min`, `max`, `step`, `gradient`, `bipolar`, `unit`, `disabled`,
    `ariaLabel`
  - Outputs: `dragStart`, `dragEnd`, `resetRequest`

Apple formats the readout from the range: whole numbers for a range wider than 10 and two
decimals otherwise, signed, with a plain "0" at zero. Web formats it from `step` and `unit`.

## Accessibility

- The slider is one adjustable element, labelled with `label` and valued with the readout.
- Apple:
  - Increment and decrement move it by one keyboard step. Named actions "Reset" and "Fine
    adjustment" do what the double tap and the long press do.
  - Keyboard, when focused: Left and Down decrease, Right and Up increase, Home and End jump to
    the ends of the range. Holding a key is one edit, which ends when the key is released.
  - The keyboard step follows the width of the range: 0.01 for a range up to 10 wide, 50 for a
    range 5000 wide or more, and 1 otherwise.
  - The hint reads "Arrow keys adjust. Double-tap resets. Hold for fine adjustment."
- Web and Windows: a slider role with arrow-key nudges of one `step`.
