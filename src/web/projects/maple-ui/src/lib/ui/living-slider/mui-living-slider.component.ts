// MuiLivingSlider — Maple UI Molecules-L1 (unified-component-catalog.md
// §2.1, contract living-slider.md). The editor's slider: a label, a value
// readout and a capsule track that can carry the gradient of what it changes.
// Its drag, fine mode, reset and keyboard behaviour is `ScrubGestureBase`,
// shared with mui-drag-bar.

import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  computed,
  input,
  viewChild,
} from '@angular/core';
import { MuiTextComponent } from '../text/mui-text.component';
import { percentInRange } from '../internal/pointer-drag';
import { ScrubGestureBase } from '../internal/scrub-gesture';
import { formatScrubValue, isScrubModified } from '../internal/scrub-math';

export type { MuiScrubResetBy } from '../internal/scrub-gesture';
export type { MuiSliderFeedback } from '../internal/scrub-math';

const THUMB_SIZE_PX = 16;

@Component({
  selector: 'mui-living-slider',
  standalone: true,
  imports: [MuiTextComponent],
  templateUrl: './mui-living-slider.component.html',
  host: { class: 'block' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class MuiLivingSliderComponent extends ScrubGestureBase {
  readonly label = input.required<string>();
  /** Accessible name override — falls back to the visible label. Lets
   * repeated instances (e.g. one "Lum" slider per grading zone) announce
   * distinctly to screen readers. */
  readonly ariaLabel = input<string | null>(null);
  /** CSS `linear-gradient(...)` string painted on the track. */
  readonly gradient = input<string>(
    'linear-gradient(90deg, var(--color-border) 0%, var(--color-border-hi) 100%)',
  );
  /** True when the range runs either side of its default — draws a notch at
   * the middle of the track. */
  readonly bipolar = input<boolean>(false);
  /** A readout the host formats itself, such as "6500 K". Without it the
   * readout follows the range. */
  readonly displayValue = input<string | null>(null);

  private readonly track = viewChild.required<ElementRef<HTMLElement>>('trackEl');

  protected readonly thumbPct = computed(() =>
    percentInRange(this.value(), this.min(), this.max(), 50),
  );

  protected readonly valueLabel = computed(
    () => this.displayValue() ?? formatScrubValue(this.value(), this.min(), this.max()),
  );

  protected readonly modified = computed(() =>
    isScrubModified(this.value(), this.defaultValue(), this.min(), this.max()),
  );

  protected scrubElement(): HTMLElement {
    return this.track().nativeElement;
  }

  /** The thumb stays inside the track, so the value spans the track less one
   * thumb. */
  protected scrubTravel(element: HTMLElement): number {
    return Math.max(element.getBoundingClientRect().width - THUMB_SIZE_PX, 1);
  }
}
