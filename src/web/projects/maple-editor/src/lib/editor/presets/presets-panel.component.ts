// presets-panel.component.ts — presets list + save/apply/delete (#1115).
//
// Shared content mounted by both editors: the retired S5 editor's presets
// pill (bottom sheet on phone/tablet, popover card on desktop) and the
// canvas-first editor's Presets dock panel (`EditorShellComponent`, #1815).
// Lists built-ins (read-only) and user presets; applying routes through
// `EditorStateService.applyPreset` (sparse merge → ONE undo entry →
// existing debounced sidecar save).
//
// Chrome is `mui-presets-panel`: the name field, the hint, the Built-in and
// Saved sections and the inline delete confirm are its own. This host loads
// the saved presets, says what a save would capture and whether one is
// possible, and saves, applies and deletes through the service.

import {
  ChangeDetectionStrategy,
  Component,
  OnInit,
  computed,
  inject,
  input,
  output,
  signal,
} from '@angular/core';

import { EditorStateService } from '../editor-state.service';
import { capturePresetFields, type Preset } from './preset-model';
import { PresetsService } from './presets.service';
import { MuiPresetsPanelComponent } from '@maple-ui';
import type { MuiPresetItem } from '@maple-ui';

@Component({
  selector: 'app-presets-panel',
  standalone: true,
  imports: [MuiPresetsPanelComponent],
  templateUrl: './presets-panel.component.html',
  host: { class: 'block h-full min-h-0' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class PresetsPanelComponent implements OnInit {
  protected readonly presets = inject(PresetsService);
  protected readonly state = inject(EditorStateService);

  readonly showTitle = input<boolean>(true);
  /** Fires after a preset was applied so the host can close the sheet. */
  readonly applied = output<void>();

  /** Draft name for the save row. */
  protected readonly draftName = signal('');

  /** Sparse capture of the current edit state — what "Save" would store. */
  protected readonly capturedFields = computed(() => {
    const adj = this.state.currentAdjustment();
    return adj ? capturePresetFields(adj) : {};
  });
  protected readonly capturedCount = computed(() => Object.keys(this.capturedFields()).length);
  protected readonly saveHint = computed(() => {
    const count = this.capturedCount();
    if (count === 0) return 'No edited settings to save — adjust something first.';
    return `Saves ${count} edited ${count === 1 ? 'setting' : 'settings'}.`;
  });
  protected readonly canSave = computed(
    () => this.capturedCount() > 0 && this.draftName().trim().length > 0 && !this.presets.busy(),
  );

  /** Built-in presets as `mui-presets-panel` items — no timestamp of their
   *  own, so the field-count summary fills the subtitle line instead. */
  protected readonly builtinItems = computed<readonly MuiPresetItem[]>(() =>
    this.presets.builtins.map((p) => ({ id: p.id, name: p.name, summary: this.fieldSummary(p) })),
  );
  protected readonly userItems = computed<readonly MuiPresetItem[]>(() =>
    this.presets.userPresets().map((p) => ({
      id: p.id,
      name: p.name,
      summary: this.fieldSummary(p),
    })),
  );

  ngOnInit(): void {
    if (!this.presets.loaded()) {
      void this.presets.load();
    }
  }

  private findPreset(id: string): Preset | null {
    return (
      this.presets.builtins.find((p) => p.id === id) ??
      this.presets.userPresets().find((p) => p.id === id) ??
      null
    );
  }

  protected onApplied(id: string): void {
    const preset = this.findPreset(id);
    if (preset && this.state.applyPreset(preset)) {
      this.applied.emit();
    }
  }

  protected async onDeleted(id: string): Promise<void> {
    // Only user presets are deletable — never resolve a built-in here even
    // if an id slipped through.
    const preset = this.presets.userPresets().find((p) => p.id === id) ?? null;
    if (preset) await this.presets.delete(preset);
  }

  protected async save(): Promise<void> {
    const created = await this.presets.save(this.draftName(), this.capturedFields());
    if (created) {
      this.draftName.set('');
    }
  }

  /** One-line summary of a preset's sparse fields, e.g. "2 settings". */
  private fieldSummary(preset: Preset): string {
    const n = Object.keys(preset.fields).length;
    return n === 1 ? '1 setting' : `${n} settings`;
  }
}
