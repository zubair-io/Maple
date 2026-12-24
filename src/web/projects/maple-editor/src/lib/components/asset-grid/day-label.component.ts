import { ChangeDetectionStrategy, Component, input } from '@angular/core';
import type { DayLabel } from './grid-rows';

/** A day's name, beside its photos or in a row of its own above them. */
@Component({
  selector: 'app-day-label',
  standalone: true,
  templateUrl: './day-label.component.html',
  styleUrl: './day-label.component.scss',
  host: { role: 'heading', 'aria-level': '2', '[class.beside]': 'beside()' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class DayLabelComponent {
  readonly day = input.required<DayLabel>();
  readonly beside = input(false);
}
