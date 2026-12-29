# Living Slider

**Tier:** Molecules-L1

## Purpose

The editor's slider: a label, a value readout and a track that can carry the gradient of what it
changes, so Temperature runs from blue to amber and Exposure from dark to light. A drag is
relative to where it started, so touching the slider never makes the value jump.

On Apple there is one slider, `MuiLivingSlider` (`Molecules/MuiLivingSlider.swift`), with its
math in `MuiLivingSliderMath` and Transit's looks in `MuiLivingSliderTransit.swift`. The editor draws it through `EditorSlider`, a binding in
MapleEditorUI that passes the editor's palette and plays its haptics. The same view also draws the
[Drag Bar](drag-bar.md) ruler as three of its styles. The web has `lib/ui/living-slider/`, which
shares its drag, fine-mode, reset and keyboard code with the web drag bar
(`lib/ui/internal/scrub-gesture.ts`), and Windows has `MuiLivingSlider.cs`.

Apple and Web behave the same. Windows is behind both; its differences are listed under States
and Accessibility. The few places where Apple and Web differ on purpose are under Platform
differences.

## Variants

- **Living** (the default): label and readout above an 8 pt capsule track with a 16 pt round
  thumb.
- **Bipolar:** a living slider whose range runs either side of its default. It adds a small notch
  at the middle of the track.
- **Gradient track:** the capsule is filled with the stops the host gives. Without stops it runs
  from the track colour to the highlighted track colour.
- **Line** (Web, `look="line"`; Apple, `style: .line`): Transit's slider. A 2 px track, filled in
  Transit's `changed` colour from the default to the value, with a readout in the same colour and no
  gradient. The thumb has a ring only while it is focused, and only on Apple.
- **Drag bar** and **vertical drag bar** (Apple): the ruler styles, described in
  [drag-bar.md](drag-bar.md). They have no label row and no thumb.

## States

- **Default:** the readout is in the value colour and the thumb has no ring.
- **Modified** (Apple and Web): when the value differs from the default, the readout turns
  `primary` and the thumb gains a 2 pt `primary` ring. Windows does not mark a modified value.
- **Focused:** the thumb shows the same ring.
- **Dragging:** the value moves by the distance dragged, in proportion to the track. The first 4 points
  are a tap's reach and do not count.
  - Apple and Web keep a continuous value. Windows snaps it to `step`.
  - The slider reports the start and the end of an edit (`onEditingChanged` and a commit on
    Apple, `dragStart` and `dragEnd` on Web), so a host can make a whole drag or a run of held
    keys one undo step.
- **Fine mode** (Apple and Web): a 0.5 s long press scales the rest of the drag to 0.25×,
  starting from the value already shown.
- **Reset:** a double tap or double click sets the value to `defaultValue`, as one edit.
- **Feedback moments** (Apple and Web): the slider tells its host when the value crosses the
  default, reaches an end of the range, is reset, or enters fine mode. The editor turns these
  into haptics where the device has them.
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
  - `style`: `.living`, `.line`, `.dragBar`, `.verticalDragBar` or `.tape`
  - `palette`
  - `onFeedback`
  - `onCommit` and `onEditingChanged`
- Web (`mui-living-slider`):
  - Inputs: `label`, `value` (two-way), `min`, `max`, `bipolar`, `defaultValue`, `gradient` (a
    CSS gradient), `displayValue`, `resetBy`, `disabled`, `ariaLabel`, `look` (`capsule` or `line`)
  - Outputs: `dragStart`, `dragEnd`, `feedback`, `resetRequest`

Without `displayValue` the readout follows the range: whole numbers for a range wider than 10
and two decimals otherwise, signed, with a plain "0" at zero.

## Accessibility

- The slider is one adjustable element, labelled with `label` and valued with the readout.
- Apple and Web:
  - Keyboard, when focused: Left and Down decrease, Right and Up increase, Home and End jump to
    the ends of the range. Holding a key is one edit, which ends when the key is released.
  - The keyboard step follows the width of the range: 0.01 for a range up to 10 wide, 50 for a
    range 5000 wide or more, and 1 otherwise.
  - The hint reads "Arrow keys adjust. Double-tap resets. Hold for fine adjustment." (Web says
    "Double-click".)
- Apple: increment and decrement move it by one keyboard step. Named actions "Reset" and "Fine
  adjustment" do what the double tap and the long press do.
- Web: a slider role whose value text is the readout.
- Windows: a slider role with arrow-key nudges of one `step`.

## Platform differences

These are kept on purpose; they are not gaps to close.

- **One view or two.** On Apple the ruler is three styles of the slider. On Web the slider and
  the [Drag Bar](drag-bar.md) are two components over one shared gesture class.
- **Who resets.** Web has `resetBy`. With `slider`, the default, it resets itself as Apple does.
  With `host` it only reports `resetRequest`, for a host whose reset is more than a value: the
  editor's panels clear an override, drop a mask control back to "not set", or write their own
  undo label.
- **Gradient.** Apple takes colour stops; Web takes a CSS gradient string.
- **Palette.** Apple takes a palette of four colours; Web is restyled through the colour tokens.
- **Disabled.** Apple follows the surrounding view's enabled state; Web takes a `disabled` input.
- **Assistive actions.** Apple's named actions and its increment and decrement have no Web
  equivalent beyond the keyboard, so Web has none.
- **Haptics.** Both report the same feedback moments. Whether they become a haptic is the
  host's business, and most browsers have none.
