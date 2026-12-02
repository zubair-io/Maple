// The editor's presets host: it owes the panel the saved list, what a save
// would capture and whether one is possible, and routes save, apply and
// delete through the service and the editor state.

import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { By } from '@angular/platform-browser';
import { MuiPresetsPanelComponent } from '@maple-ui';
import { describe, expect, it, vi } from 'vitest';
import { EditorStateService } from '../editor-state.service';
import { defaultAdjustmentModel } from '../../models/adjustment-model';
import { PresetsPanelComponent } from './presets-panel.component';
import { PresetsService } from './presets.service';
import type { Preset } from './preset-model';

const FLAT = {
  id: 'flat',
  name: 'Flat',
  fields: { contrast: -50, saturation: -10 },
} as unknown as Preset;
const MOODY = { id: 'u1', name: 'Moody', fields: { exposure: -0.5 } } as unknown as Preset;

function render(options: { edited?: boolean; loaded?: boolean; busy?: boolean } = {}) {
  const adjustment = signal(
    options.edited === false
      ? defaultAdjustmentModel()
      : { ...defaultAdjustmentModel(), exposure: 0.7, contrast: 12 },
  );
  const presets = {
    builtins: [FLAT],
    userPresets: signal<Preset[]>([MOODY]),
    loaded: signal(options.loaded ?? true),
    busy: signal(options.busy ?? false),
    error: signal<string | null>(null),
    load: vi.fn(async () => undefined),
    save: vi.fn(async () => MOODY),
    delete: vi.fn(async () => undefined),
  };
  const state = { currentAdjustment: adjustment, applyPreset: vi.fn(() => true) };
  TestBed.configureTestingModule({
    providers: [
      { provide: PresetsService, useValue: presets },
      { provide: EditorStateService, useValue: state },
    ],
  });
  const fixture = TestBed.createComponent(PresetsPanelComponent);
  let appliedCount = 0;
  fixture.componentInstance.applied.subscribe(() => appliedCount++);
  fixture.detectChanges();
  const panel: MuiPresetsPanelComponent = fixture.debugElement.query(
    By.directive(MuiPresetsPanelComponent),
  ).componentInstance;
  return { fixture, panel, presets, state, applied: () => appliedCount };
}

describe('PresetsPanelComponent', () => {
  it('lists the built-in and saved presets with what each holds', () => {
    const { panel } = render();
    expect(panel.builtIn()).toEqual([{ id: 'flat', name: 'Flat', summary: '2 settings' }]);
    expect(panel.saved()).toEqual([{ id: 'u1', name: 'Moody', summary: '1 setting' }]);
  });

  it('loads the saved presets when they are not loaded yet, and says so', () => {
    const { panel, presets } = render({ loaded: false });
    expect(presets.load).toHaveBeenCalledTimes(1);
    expect(panel.loading()).toBe(true);
  });

  it('says what a save would capture and allows it only with edits and a name', () => {
    const { fixture, panel } = render();
    expect(panel.saveHint()).toBe('Saves 2 edited settings.');
    expect(panel.canSave()).toBe(false);
    panel.draftName.set('Evening');
    fixture.detectChanges();
    expect(panel.canSave()).toBe(true);
  });

  it('says there is nothing to save when nothing is edited', () => {
    const { fixture, panel } = render({ edited: false });
    panel.draftName.set('Evening');
    fixture.detectChanges();
    expect(panel.saveHint()).toBe('No edited settings to save — adjust something first.');
    expect(panel.canSave()).toBe(false);
  });

  it('does not allow a save while the service is busy', () => {
    const { fixture, panel } = render({ busy: true });
    panel.draftName.set('Evening');
    fixture.detectChanges();
    expect(panel.canSave()).toBe(false);
  });

  it('saves the captured fields under the draft name and clears the name', async () => {
    const { fixture, panel, presets } = render();
    panel.draftName.set('Evening');
    fixture.detectChanges();
    panel.saveRequested.emit();
    await fixture.whenStable();
    expect(presets.save).toHaveBeenCalledWith(
      'Evening',
      expect.objectContaining({ exposure: 0.7 }),
    );
    expect(panel.draftName()).toBe('');
  });

  it('applies a preset through the editor state and tells its host', () => {
    const { panel, state, applied } = render();
    panel.applied.emit('flat');
    expect(state.applyPreset).toHaveBeenCalledWith(FLAT);
    expect(applied()).toBe(1);
  });

  it('deletes only a saved preset', async () => {
    const { panel, presets } = render();
    panel.deleted.emit('flat');
    panel.deleted.emit('u1');
    await Promise.resolve();
    expect(presets.delete).toHaveBeenCalledTimes(1);
    expect(presets.delete).toHaveBeenCalledWith(MOODY);
  });

  it('passes the service error to the panel', () => {
    const { fixture, panel, presets } = render();
    presets.error.set('Could not save the preset.');
    fixture.detectChanges();
    expect(panel.errorText()).toBe('Could not save the preset.');
  });
});
