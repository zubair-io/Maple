// drag-bar.component.ts — responsive-program S5b (#625).
//
// The editor's ruler for the armed (tool, subParam) pair. Chrome and gesture
// (a drag that never jumps on touch-down, long-press fine mode, the feedback
// moments) are `mui-drag-bar`'s; this wrapper translates the pair's internal
// value in and out of `EditorStateService`, makes a drag one undo step, and
// turns the ruler's feedback into the editor's haptics. A double click resets
// through the service, because a tool's default is not always the middle of
// the ruler.
//
// Spec: docs/design/responsive-program/s5-editor.md §3.

import { ChangeDetectionStrategy, Component, computed, inject } from '@angular/core';
import { MuiDragBarComponent, type MuiSliderFeedback } from '@maple-ui';
import { EditorStateService } from './editor-state.service';

const VALUE_MIN = -100;
const VALUE_MAX = 100;

@Component({
  selector: 'app-drag-bar',
  standalone: true,
  imports: [MuiDragBarComponent],
  templateUrl: './drag-bar.component.html',
  host: { class: 'block h-[30px] px-6 [touch-action:none]' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class DragBarComponent {
  readonly state = inject(EditorStateService);

  readonly valueMin = VALUE_MIN;
  readonly valueMax = VALUE_MAX;

  /** Internal value the marker reflects — the service derives it from
   *  the armed (tool, subParam) pair (#1108), so the marker tracks the
   *  armed sub-param's mapping on multi-param tools. */
  readonly internalValue = computed(() => this.state.armedInternalValue());

  readonly ariaLabel = computed(() => `Drag bar marker, value ${this.state.armedDisplayValue()}`);

  onValueChange(v: number): void {
    this.state.setArmedInternalValue(v);
  }

  onDragStart(): void {
    this.state.commit();
    // Commit-on-release sub-params (Noise → Deep / Prefilter, #1153) park
    // their value for the gesture instead of re-developing per pointer move;
    // for every other tool this is inert.
    this.state.beginGesture();
  }

  onDragEnd(): void {
    this.state.fineMode.set(false);
    // Release is the commit point for deferred (decode-product) sub-params.
    this.state.endGesture();
  }

  onFeedback(moment: MuiSliderFeedback): void {
    if (moment === 'notch') {
      this.state.haptic('zero-cross');
    } else if (moment === 'limit') {
      this.state.haptic('extreme');
    } else {
      this.state.fineMode.set(true);
      this.state.haptic('switch');
    }
  }

  /** Each tool snaps to its canonical default (Color NR → 25, Sharpen → 40,
   *  Temp → 6500), not the internal-zero point, which is off-default for a
   *  one-sided tool. */
  onReset(): void {
    this.state.resetArmedTool();
  }
}
