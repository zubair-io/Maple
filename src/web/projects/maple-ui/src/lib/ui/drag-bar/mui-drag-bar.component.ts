// MuiDragBar — Maple UI Molecules-L1 (unified-component-catalog.md §2.1,
// contract drag-bar.md). A tick-marked ruler for scrubbing one value: only a
// strip of ticks and a marker, so what it adjusts stays visible. Its drag,
// fine mode, reset and keyboard behaviour is `ScrubGestureBase`, shared with
// mui-living-slider. A drag always moves relative to where it started, so
// touching the ruler never makes the value jump.

import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  computed,
  input,
  viewChild,
} from '@angular/core';
import { percentInRange } from '../internal/pointer-drag';
import { ScrubGestureBase } from '../internal/scrub-gesture';
import { formatScrubValue } from '../internal/scrub-math';

export interface MuiDragBarTick {
  readonly pct: number;
  readonly emphasized: boolean;
}

/** `scale` moves a marker along a fixed scale. `tape` is Transit's ruler: the
 * scale moves under a fixed needle, so a small screen gets a long scale. */
export type MuiDragBarLook = 'scale' | 'tape';

const TAPE_WIDTHS = 3;
const TICK_COUNT = 21;
const CENTER_TICK_INDEX = 10;

function buildTicks(): readonly MuiDragBarTick[] {
  return Array.from({ length: TICK_COUNT }, (_, i) => ({
    pct: (i / (TICK_COUNT - 1)) * 100,
    emphasized: i === CENTER_TICK_INDEX,
  }));
}

@Component({
  selector: 'mui-drag-bar',
  standalone: true,
  templateUrl: './mui-drag-bar.component.html',
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { class: 'block' },
})
export class MuiDragBarComponent extends ScrubGestureBase {
  readonly look = input<MuiDragBarLook>('scale');
  /** The accessible name; the ruler draws no label row. */
  readonly label = input<string>('Scrub');
  /** A value-carrying accessible name that replaces `label`, for a host
   * whose readout lives elsewhere. */
  readonly ariaLabel = input<string | null>(null);
  /** CSS `linear-gradient(...)` string. When given, an 8 px capsule filled
   * with it replaces the 1 px baseline. */
  readonly gradient = input<string | null>(null);
  /** The spoken value, for a host that formats its own readout. */
  readonly displayValue = input<string | null>(null);
  /** Passed through as the ruler's own `data-testid`, so an integration test
   * can find and drive the interactive element directly. */
  readonly testId = input<string | null>(null);

  private readonly bar = viewChild.required<ElementRef<HTMLElement>>('barEl');

  protected readonly ticks = buildTicks();

  protected readonly markerPct = computed(() =>
    percentInRange(this.value(), this.min(), this.max(), 50),
  );

  /** Where the tape's start and its default tick sit, in ruler widths. */
  protected readonly tape = computed(() => ({
    width: TAPE_WIDTHS * 100,
    left: 50 - this.markerPct() * TAPE_WIDTHS,
    zero: percentInRange(this.defaultValue(), this.min(), this.max(), 50),
  }));

  protected readonly valueText = computed(
    () => this.displayValue() ?? formatScrubValue(this.value(), this.min(), this.max()),
  );

  protected scrubElement(): HTMLElement {
    return this.bar().nativeElement;
  }

  protected scrubTravel(element: HTMLElement): number {
    const widths = this.look() === 'tape' ? TAPE_WIDTHS : 1;
    return Math.max(element.getBoundingClientRect().width * widths, 1);
  }

  protected override scrubDirection(): 1 | -1 {
    return this.look() === 'tape' ? -1 : 1;
  }
}
