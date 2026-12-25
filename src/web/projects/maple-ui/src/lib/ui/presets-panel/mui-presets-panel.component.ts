// MuiPresetsPanel — Maple UI Organisms (unified-component-catalog.md §4.3
// "Inspectors & panels", contract presets-panel.md). Name and save the
// current edit, then apply or delete presets from a scrolling list of
// built-in and saved ones.
//
// The host owns the draft name and says whether a save is possible and what
// it would capture; the panel reports save, apply and delete. Delete is
// two-step: the ✕ on a saved preset turns its row into an inline "Delete?"
// confirm, so there is no dialog.

import { NgTemplateOutlet } from '@angular/common';
import { ChangeDetectionStrategy, Component, input, model, output, signal } from '@angular/core';
import { MuiIconComponent } from '../icon/mui-icon.component';
import { MuiTextComponent } from '../text/mui-text.component';

export interface MuiPresetItem {
  readonly id: string;
  readonly name: string;
  /** What the preset holds, such as "3 settings". */
  readonly summary: string;
}

@Component({
  selector: 'mui-presets-panel',
  standalone: true,
  imports: [MuiIconComponent, MuiTextComponent, NgTemplateOutlet],
  templateUrl: './mui-presets-panel.component.html',
  host: { class: 'block h-full min-h-0' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class MuiPresetsPanelComponent {
  /** Off when the host already names the panel. */
  readonly showTitle = input<boolean>(true);
  readonly builtIn = input.required<readonly MuiPresetItem[]>();
  readonly saved = input.required<readonly MuiPresetItem[]>();
  readonly loading = input<boolean>(false);
  readonly draftName = model<string>('');
  readonly canSave = input.required<boolean>();
  /** What a save would capture, or why there is nothing to save. */
  readonly saveHint = input.required<string>();
  /** The host's reason for the last failed save or delete. */
  readonly errorText = input<string | null>(null);
  /** The panel's own `data-testid`. */
  readonly testId = input<string>('presets-panel');

  readonly saveRequested = output<void>();
  /** The id of the preset to apply. */
  readonly applied = output<string>();
  /** The id of the saved preset whose delete was confirmed. */
  readonly deleted = output<string>();

  protected readonly confirmingDeleteId = signal<string | null>(null);

  protected onDraftInput(event: Event): void {
    this.draftName.set((event.target as HTMLInputElement).value);
  }

  protected save(): void {
    if (this.canSave()) this.saveRequested.emit();
  }

  protected requestDelete(id: string): void {
    this.confirmingDeleteId.set(id);
  }

  protected cancelDelete(): void {
    this.confirmingDeleteId.set(null);
  }

  protected confirmDelete(id: string): void {
    this.confirmingDeleteId.set(null);
    this.deleted.emit(id);
  }
}
