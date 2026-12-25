// The drag, fine-mode, reset and keyboard contract shared by the scrub
// controls (mui-living-slider, mui-drag-bar — unified-component-catalog.md
// §2.1), so the slider and the ruler cannot drift apart. It mirrors Apple's
// `MuiLivingSlider`, whose ruler styles are the same view. Not part of the
// public API surface (see ../public-api.ts).

import {
  Directive,
  HostListener,
  type OnDestroy,
  input,
  model,
  output,
  signal,
} from '@angular/core';
import {
  FINE_MODE_HOLD_MS,
  FINE_MODE_SENSITIVITY,
  type MuiSliderFeedback,
  clampToRange,
  scrubFeedback,
  scrubKeyboardStep,
} from './scrub-math';

/** Who performs a reset. `slider` sets the value to `defaultValue` itself;
 * `host` only reports the request, for a host whose reset is more than a
 * value (clearing an override, dropping a field back to "not set"). */
export type MuiScrubResetBy = 'slider' | 'host';

// A press still counts as held within this drift, as on Apple.
const HOLD_DRIFT_PX = 10;

function keyTarget(key: string, value: number, min: number, max: number): number | null {
  if (key === 'Home') return min;
  if (key === 'End') return max;
  const step = scrubKeyboardStep(min, max);
  if (key === 'ArrowLeft' || key === 'ArrowDown') return value - step;
  if (key === 'ArrowRight' || key === 'ArrowUp') return value + step;
  return null;
}

@Directive()
export abstract class ScrubGestureBase implements OnDestroy {
  readonly value = model<number>(0);
  readonly min = input<number>(-100);
  readonly max = input<number>(100);
  /** The reset target, the value a modified mark compares against, and the
   * notch a drag reports crossing. */
  readonly defaultValue = input<number>(0);
  readonly resetBy = input<MuiScrubResetBy>('slider');
  readonly disabled = input<boolean>(false);

  /** `dragStart` fires once before the first change of a pointer drag, a held
   * key or a reset, and `dragEnd` once when that edit ends, so a host can
   * make the whole edit one undo step. */
  readonly dragStart = output<void>();
  readonly dragEnd = output<void>();
  readonly feedback = output<MuiSliderFeedback>();
  /** Fired by a double click when `resetBy` is `host`. */
  readonly resetRequest = output<void>();

  readonly dragging = signal(false);
  /** True while a drag runs at reduced sensitivity. */
  readonly fineMode = signal(false);

  private activePointerId: number | null = null;
  private anchorPosition = 0;
  private anchorValue = 0;
  private lastPosition = 0;
  private travelLength = 0;
  private holdTimer: ReturnType<typeof setTimeout> | null = null;
  private keyEditActive = false;

  /** The element a drag is measured against and captured on. */
  protected abstract scrubElement(): HTMLElement | undefined;
  /** How far the pointer travels for the whole range, in CSS pixels. */
  protected abstract scrubTravel(element: HTMLElement): number;

  /** `-1` where the scale moves under a fixed marker, so the finger pushes
   * the scale rather than the marker. */
  protected scrubDirection(): 1 | -1 {
    return 1;
  }

  onPointerDown(event: PointerEvent): void {
    if (this.disabled() || event.button !== 0 || this.dragging()) return;
    const element = this.scrubElement();
    if (!element) return;

    this.travelLength = this.scrubTravel(element);
    this.dragging.set(true);
    this.activePointerId = event.pointerId;
    this.anchorPosition = event.clientX;
    this.lastPosition = event.clientX;
    this.anchorValue = this.value();
    element.setPointerCapture(event.pointerId);
    this.dragStart.emit();
    this.holdTimer = setTimeout(() => this.enterFineMode(), FINE_MODE_HOLD_MS);
  }

  onPointerMove(event: PointerEvent): void {
    if (!this.dragging() || event.pointerId !== this.activePointerId) return;
    if (this.travelLength <= 0) return;
    this.lastPosition = event.clientX;
    if (Math.abs(this.lastPosition - this.anchorPosition) > HOLD_DRIFT_PX) this.clearHold();
    const sensitivity = this.fineMode() ? FINE_MODE_SENSITIVITY : 1;
    const delta =
      ((this.lastPosition - this.anchorPosition) / this.travelLength) * (this.max() - this.min());
    this.move(this.anchorValue + delta * sensitivity * this.scrubDirection());
  }

  onPointerUp(event: PointerEvent): void {
    if (!this.dragging() || event.pointerId !== this.activePointerId) return;
    this.endDrag();
  }

  onKeydown(event: KeyboardEvent): void {
    if (this.disabled() || event.metaKey || event.ctrlKey || event.altKey) return;
    const target = keyTarget(event.key, this.value(), this.min(), this.max());
    if (target === null) return;
    event.preventDefault();
    event.stopPropagation();
    if (!this.keyEditActive) {
      this.keyEditActive = true;
      this.dragStart.emit();
    }
    this.move(target);
  }

  @HostListener('keyup', ['$event'])
  onKeyup(event: KeyboardEvent): void {
    if (keyTarget(event.key, 0, 0, 1) === null) return;
    this.endKeyEdit();
  }

  /** The key-up of a key held while focus leaves goes to another element. */
  @HostListener('focusout')
  onFocusOut(): void {
    this.endKeyEdit();
  }

  @HostListener('dblclick')
  onDoubleClick(): void {
    if (this.disabled()) return;
    if (this.resetBy() === 'host') {
      this.resetRequest.emit();
      return;
    }
    const target = clampToRange(this.defaultValue(), this.min(), this.max());
    if (target === this.value()) return;
    this.feedback.emit('selection');
    this.dragStart.emit();
    this.value.set(target);
    this.dragEnd.emit();
  }

  ngOnDestroy(): void {
    if (this.dragging()) this.endDrag();
    this.endKeyEdit();
  }

  private move(proposed: number): void {
    const from = this.value();
    const to = clampToRange(proposed, this.min(), this.max());
    if (to === from) return;
    const moment = scrubFeedback(from, to, this.min(), this.max(), this.defaultValue());
    if (moment) this.feedback.emit(moment);
    this.value.set(to);
  }

  /** The press may drift a little before it counts as held, so fine mode
   * anchors at the value already shown: the lower sensitivity applies only to
   * movement from here on and the value never snaps back. */
  private enterFineMode(): void {
    this.holdTimer = null;
    if (!this.dragging() || this.fineMode()) return;
    this.anchorValue = this.value();
    this.anchorPosition = this.lastPosition;
    this.fineMode.set(true);
    this.feedback.emit('selection');
  }

  private clearHold(): void {
    if (!this.holdTimer) return;
    clearTimeout(this.holdTimer);
    this.holdTimer = null;
  }

  private endDrag(): void {
    this.clearHold();
    this.fineMode.set(false);
    this.dragging.set(false);
    this.activePointerId = null;
    this.dragEnd.emit();
  }

  private endKeyEdit(): void {
    if (!this.keyEditActive) return;
    this.keyEditActive = false;
    this.dragEnd.emit();
  }
}
