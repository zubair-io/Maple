import {
  ChangeDetectionStrategy,
  Component,
  computed,
  input,
  model,
  output,
  ElementRef,
  viewChild,
} from '@angular/core';
import { MuiContextMenuComponent, MapleIconComponent, type MuiContextMenuEntry } from '@maple-ui';
import type { AdjustmentModel } from '../../models/adjustment-model';
import { HistogramComponent } from '../scopes/histogram.component';

export type EditorMenuAction =
  | 'redo'
  | 'reset'
  | 'scopes'
  | 'info'
  | 'history'
  | 'export'
  | 'commands';

/** The top of the Transit editor: the histogram, Auto, Undo, Before and More
 * in one pill, and a round Close. */
@Component({
  selector: 'editor-pill',
  standalone: true,
  imports: [HistogramComponent, MuiContextMenuComponent, MapleIconComponent],
  templateUrl: './editor-pill.component.html',
  styleUrl: './editor-pill.component.scss',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class EditorPillComponent {
  readonly adjustment = input.required<AdjustmentModel | null>();
  readonly autoDisabled = input(false);
  readonly autoBusy = input(false);
  readonly canUndo = input(false);
  readonly canRedo = input(false);
  readonly before = input(false);
  readonly beforeLatched = input(false);
  readonly scopesOpen = input(false);
  readonly menuOpen = model(false);
  private readonly moreButton = viewChild.required<ElementRef<HTMLElement>>('more');

  readonly auto = output<void>();
  readonly undo = output<void>();
  readonly comparePress = output<PointerEvent>();
  readonly compareRelease = output<void>();
  readonly compareCancel = output<void>();
  readonly compareClick = output<MouseEvent>();
  readonly menu = output<EditorMenuAction>();
  readonly close = output<void>();

  protected readonly entries = computed<readonly MuiContextMenuEntry[]>(() => {
    const empty = !this.adjustment();
    return [
      { id: 'redo', label: 'Redo', icon: 'redo-uturn', disabled: !this.canRedo() },
      { id: 'reset', label: 'Reset photo', icon: 'revert', disabled: empty },
      { divider: true },
      { id: 'info', label: 'Info', icon: 'info', disabled: empty },
      { id: 'scopes', label: 'Scopes', icon: 'scope', disabled: empty },
      { id: 'history', label: 'Snapshots and history', icon: 'history', disabled: empty },
      { id: 'commands', label: 'All commands', icon: 'search-sliders' },
      { divider: true },
      { id: 'export', label: 'Export', icon: 'export', disabled: empty },
    ];
  });

  protected choose(id: string): void {
    this.menuOpen.set(false);
    this.moreButton().nativeElement.focus();
    this.menu.emit(id as EditorMenuAction);
  }
}
